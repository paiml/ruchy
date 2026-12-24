//! Blocks and statements.

use super::expr::K;
use super::finish::Need;
use super::pat::PatCx;
use super::{Fx, Names, Resolver, R};
use crate::ast::{Expr, ExprKind, Pattern, Stmt, TyExpr};
use crate::lex::Pos;
use crate::typed::{TKind, TStmt};
use crate::types::{Size, Ty};
use crate::Error;

/// The variable an assignment target starts from.
fn place_root(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Var(name) => Some(name),
        ExprKind::Field(inner, _) | ExprKind::Index(inner, _) => place_root(inner),
        _ => None,
    }
}

impl Fx<'_> {
    /// A block. Its value is that of a last statement that is an
    /// expression, and unit otherwise. `top` marks the outermost block of
    /// a function.
    pub(crate) fn block(&mut self, stmts: &[Stmt], want: Option<&Ty>, top: bool) -> R<K> {
        let mark = self.locals.len();
        let mut out = Vec::new();
        let mut ty = Ty::unit();
        for (i, s) in stmts.iter().enumerate() {
            match s {
                Stmt::Expr(e) if i + 1 == stmts.len() => {
                    let last = match want {
                        Some(w) => self.check(e, w)?,
                        None => self.infer(e)?,
                    };
                    ty = want.cloned().unwrap_or_else(|| last.ty.clone());
                    out.push(TStmt::Expr(last));
                }
                other => out.push(self.stmt(other, top)?),
            }
        }
        self.locals.truncate(mark);
        Ok((TKind::Block(out), ty))
    }

    /// A statement that is not the value of its block.
    fn stmt(&mut self, s: &Stmt, top: bool) -> R<TStmt> {
        match s {
            Stmt::Let {
                mutable,
                pat,
                ty,
                value,
                pos,
            } => self.let_(*mutable, pat, ty.as_ref(), value, *pos),
            Stmt::Open {
                size,
                name,
                value,
                pos,
            } => self.open(size, name, value, *pos, top),
            Stmt::Assign { target, value, pos } => self.assign(target, value, *pos),
            Stmt::For {
                var,
                lo,
                hi,
                body,
                pos,
            } => self.for_(var, lo, hi, body, *pos),
            Stmt::While { cond, body, pos } => {
                let cond = self.check(cond, &Ty::Bool)?;
                let body = self.check(body, &Ty::unit())?;
                let pos = *pos;
                Ok(TStmt::While { cond, body, pos })
            }
            // A value that is not unit must be used.
            Stmt::Expr(e) => Ok(TStmt::Expr(self.check(e, &Ty::unit())?)),
        }
    }

    fn let_(
        &mut self,
        mutable: bool,
        pat: &Pattern,
        ty: Option<&TyExpr>,
        value: &Expr,
        pos: Pos,
    ) -> R<TStmt> {
        let (value, bound) = match ty {
            Some(t) => {
                let mut r = Resolver {
                    arity: &self.env.arity,
                    ty_params: Names::Fixed(&[]),
                    sizes: Names::Fixed(&self.sizes),
                    pos,
                };
                let want = r.ty(t)?;
                (self.check(value, &want)?, want)
            }
            None => {
                let value = self.infer(value)?;
                let ty = value.ty.clone();
                (value, ty)
            }
        };
        if mutable && !matches!(pat, Pattern::Var(_)) {
            return Err(Error::at(pos, "`let mut` binds one name"));
        }
        let cx = PatCx {
            pos,
            mark: self.locals.len(),
            can_fail: false,
            mutable,
        };
        let pat = self.pattern(pat, &bound, &cx)?;
        Ok(TStmt::Let {
            mutable,
            pat,
            value,
            pos,
        })
    }

    /// `let ⟨n, v⟩ := xs`. The size name stays in scope to the end of the
    /// function, which is why only the outermost block may open a vector:
    /// nothing whose type mentions the size can outlive it.
    fn open(&mut self, size: &str, name: &str, value: &Expr, pos: Pos, top: bool) -> R<TStmt> {
        if !top {
            return Err(Error::at(
                pos,
                "a vector can be opened only in the outermost block of a function",
            ));
        }
        let value = self.infer(value)?;
        let elem = match self.st.shallow(&value.ty) {
            Ty::Vec(elem, s) if self.st.shallow_size(&s) == Size::Unknown => *elem,
            _ => {
                let shown = self.show(&value.ty);
                return Err(Error::at(
                    value.pos,
                    format!("only a `Vec T ?` can be opened, and this is a {shown}"),
                ));
            }
        };
        if size == name || self.lookup(size).is_some() || self.sizes.iter().any(|s| s == size) {
            return Err(Error::at(
                pos,
                format!("the name `{size}` is already in use"),
            ));
        }
        self.sizes.push(size.to_string());
        let ty = Ty::Vec(Box::new(elem), Size::Param(size.to_string()));
        self.bind(name, ty, false);
        Ok(TStmt::Open {
            size: size.to_string(),
            name: name.to_string(),
            value,
            pos,
        })
    }

    fn assign(&mut self, target: &Expr, value: &Expr, pos: Pos) -> R<TStmt> {
        let err = |msg: String| Err(Error::at(pos, msg));
        let Some(root) = place_root(target) else {
            return err("cannot assign to this".to_string());
        };
        let Some(local) = self.lookup(root) else {
            return err(format!(
                "cannot assign to `{root}`: it is not a local variable"
            ));
        };
        if !local.mutable {
            return err(format!(
                "cannot assign to `{root}`: declare it with `let mut`"
            ));
        }
        if local.depth != self.lambda_depth {
            return err(format!(
                "a `fun` cannot assign to `{root}`, a variable from outside it"
            ));
        }
        let target = self.infer(target)?;
        if matches!(target.kind, TKind::Len(_)) {
            return err("cannot assign to a length".to_string());
        }
        if let TKind::Index(of, _) = &target.kind {
            if self.st.shallow(&of.ty) == Ty::Str {
                return err("cannot assign to a byte of a `Str`".to_string());
            }
        }
        let value = self.check(value, &target.ty)?;
        Ok(TStmt::Assign { target, value, pos })
    }

    fn for_(&mut self, var: &str, lo: &Expr, hi: &Expr, body: &Expr, pos: Pos) -> R<TStmt> {
        let lo = self.infer(lo)?;
        let hi = self.check(hi, &lo.ty)?;
        let var_ty = lo.ty.clone();
        let what = "a `for` range".to_string();
        self.needs.push((Need::Count, var_ty.clone(), pos, what));
        let mark = self.locals.len();
        self.bind(var, var_ty.clone(), false);
        let body = self.check(body, &Ty::unit())?;
        self.locals.truncate(mark);
        Ok(TStmt::For {
            var: var.to_string(),
            var_ty,
            lo,
            hi,
            body,
            pos,
        })
    }
}
