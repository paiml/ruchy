//! The end of a function: integer literals take their default type, the
//! postponed operand checks run, and every type in the tree is made final.

use super::{Fx, R};
use crate::ast::UnOp;
use crate::lex::Pos;
use crate::typed::{TExpr, TKind, TPat, TStmt};
use crate::types::{Size, Ty, TypeDefBody};
use crate::Error;

/// What an operator asks of its operand type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Need {
    /// `+ - * / %`: a number, or a vector of numbers whose length is not
    /// hidden, since the two operands must have one length.
    Num,
    /// Unary `-`: `Int` or `f64`, or a vector of them.
    Neg,
    /// `< <= > >=`: a number.
    Ord,
    /// `== !=`: no function and no `secret` inside.
    Eq,
    /// The bounds of a `for`: `Int` or `Nat`.
    Count,
}

/// Whether an unknown type or size is left in the type.
fn open(t: &Ty) -> bool {
    match t {
        Ty::Var(_) => true,
        Ty::Int | Ty::Nat | Ty::F64 | Ty::F32 | Ty::Bool | Ty::Str | Ty::Param(_) => false,
        Ty::Vec(elem, size) => matches!(size, Size::Var(_)) || open(elem),
        // A `Fin` of no stated size would be a place in no vector.
        Ty::Fin(size) => !matches!(size, Size::Const(_) | Size::Param(_)),
        Ty::Tuple(items) | Ty::Named(_, items) => items.iter().any(open),
        Ty::Fn(params, ret) => params.iter().any(open) || open(ret),
        Ty::Secret(inner) => open(inner),
    }
}

fn too_big(n: u64, ty: &Ty, pos: Pos) -> R<()> {
    if *ty == Ty::Int && n > i64::MAX as u64 {
        return Err(Error::at(
            pos,
            format!("the integer {n} does not fit in Int"),
        ));
    }
    Ok(())
}

fn children(kind: &mut TKind) -> Vec<&mut TExpr> {
    match kind {
        TKind::Int(_)
        | TKind::Float(_)
        | TKind::Str(_)
        | TKind::Bool(_)
        | TKind::Local(_)
        | TKind::Global(_)
        | TKind::Prim(_) => Vec::new(),
        TKind::Ctor { args, .. } | TKind::Tuple(args) | TKind::List(args) => {
            args.iter_mut().collect()
        }
        TKind::App(f, args) => std::iter::once(&mut **f).chain(args).collect(),
        TKind::Bin(_, a, b) | TKind::Index(a, b) => vec![a, b],
        TKind::Un(_, a)
        | TKind::Field(a, _)
        | TKind::Len(a)
        | TKind::Proj(a, _)
        | TKind::Try(a)
        | TKind::Fun(_, a) => vec![a],
        TKind::If(c, t, f) => {
            let mut out: Vec<&mut TExpr> = vec![c, t];
            out.extend(f.as_deref_mut());
            out
        }
        TKind::Match(s, arms) => std::iter::once(&mut **s)
            .chain(arms.iter_mut().map(|a| &mut a.body))
            .collect(),
        TKind::Record(fields) => fields.iter_mut().map(|(_, e)| e).collect(),
        TKind::Block(stmts) => stmts.iter_mut().flat_map(stmt_children).collect(),
    }
}

fn stmt_children(s: &mut TStmt) -> Vec<&mut TExpr> {
    match s {
        TStmt::Let { value, .. } | TStmt::Open { value, .. } => vec![value],
        TStmt::Assign { target, value, .. } => vec![target, value],
        TStmt::For { lo, hi, body, .. } => vec![lo, hi, body],
        TStmt::While { cond, body, .. } => vec![cond, body],
        TStmt::Expr(e) => vec![e],
    }
}

impl Fx<'_> {
    pub(crate) fn finish(mut self, exprs: &mut [&mut TExpr]) -> R<()> {
        self.st.default_literals();
        for (need, ty, pos, what) in std::mem::take(&mut self.needs) {
            let ty = self.st.zonk(&ty, false);
            if open(&ty) {
                return Err(Error::at(
                    pos,
                    format!("cannot infer the operand type of {what}; add an annotation"),
                ));
            }
            if let (Need::Num, Ty::Vec(_, Size::Unknown)) = (need, &ty) {
                return Err(Error::at(
                    pos,
                    format!("{what} needs two vectors of one known length, found {ty}"),
                ));
            }
            if !self.meets(need, &ty) {
                return Err(Error::at(pos, format!("{what} cannot be used with {ty}")));
            }
        }
        for (name, params, ret, pos) in std::mem::take(&mut self.prim_uses) {
            self.prim_use(&name, &params, &ret, pos)?;
        }
        for e in exprs {
            self.fin_expr(e)?;
        }
        Ok(())
    }

    /// A built-in that is given a secret gives a secret back. Its type
    /// lets it take one only if it is marked secret-safe. The one that
    /// gives back what is not secret is `prelude::RELEASES`. `fin` reads
    /// the length of its vector and no element, and neither its vector
    /// nor its number can be `secret` (no public type takes one), so the
    /// place it gives is not secret, whatever the elements are.
    fn prim_use(&self, name: &str, params: &[Ty], ret: &Ty, pos: Pos) -> R<()> {
        let holds = |t: &Ty| {
            let t = self.st.zonk(t, false);
            self.env.holds_secret(&t, &mut Vec::new())
        };
        if name != "fin"
            && !crate::prelude::RELEASES.contains(&name)
            && params.iter().any(holds)
            && !holds(ret)
        {
            let ret = self.st.zonk(ret, false);
            return Err(Error::at(
                pos,
                format!("`{name}` is given a secret here, so its result must be secret, and it is {ret}"),
            ));
        }
        Ok(())
    }

    fn meets(&self, need: Need, ty: &Ty) -> bool {
        let scalar = |t: &Ty| match need {
            Need::Num | Need::Ord => matches!(t, Ty::Int | Ty::Nat | Ty::F64 | Ty::F32),
            Need::Neg => matches!(t, Ty::Int | Ty::F64 | Ty::F32),
            Need::Count => matches!(t, Ty::Int | Ty::Nat),
            Need::Eq => false,
        };
        match (need, ty) {
            (Need::Eq, _) => self.eq_ok(ty, &mut Vec::new()),
            (Need::Num | Need::Neg, Ty::Vec(elem, _)) => scalar(elem),
            _ => scalar(ty),
        }
    }

    /// Whether values of the type can be compared for equality with a
    /// public answer. `seen` holds the declared types already entered.
    fn eq_ok(&self, ty: &Ty, seen: &mut Vec<String>) -> bool {
        match ty {
            Ty::Int
            | Ty::Nat
            | Ty::Fin(_)
            | Ty::F64
            | Ty::F32
            | Ty::Bool
            | Ty::Str
            | Ty::Param(_) => true,
            Ty::Fn(..) | Ty::Secret(_) | Ty::Var(_) => false,
            Ty::Vec(elem, _) => self.eq_ok(elem, seen),
            Ty::Tuple(items) => items.iter().all(|t| self.eq_ok(t, seen)),
            Ty::Named(name, args) => {
                if !args.iter().all(|t| self.eq_ok(t, seen)) {
                    return false;
                }
                if seen.contains(name) {
                    return true;
                }
                seen.push(name.clone());
                match &self.env.types[name].body {
                    TypeDefBody::Record(fields) => fields.iter().all(|(_, t)| self.eq_ok(t, seen)),
                    TypeDefBody::Variants(variants) => variants
                        .iter()
                        .all(|(_, tys)| tys.iter().all(|t| self.eq_ok(t, seen))),
                }
            }
        }
    }

    fn fin_ty(&self, ty: &mut Ty, pos: Pos) -> R<()> {
        *ty = self.st.zonk(ty, false);
        if open(ty) {
            return Err(Error::at(
                pos,
                "cannot infer the type here; add an annotation",
            ));
        }
        Ok(())
    }

    fn fin_expr(&self, e: &mut TExpr) -> R<()> {
        let pos = e.pos;
        self.fin_ty(&mut e.ty, pos)?;
        match &mut e.kind {
            TKind::Int(n) => too_big(*n, &e.ty, pos)?,
            TKind::Float(x) if e.ty == Ty::F32 && x.is_finite() && (*x as f32).is_infinite() => {
                return Err(Error::at(
                    pos,
                    format!("the float {x:?} does not fit in f32"),
                ));
            }
            // `-9223372036854775808` is an Int though its digits alone are not.
            TKind::Un(UnOp::Neg, inner) if inner.kind == TKind::Int(1 << 63) => {
                return self.fin_ty(&mut inner.ty, pos);
            }
            TKind::Match(scrutinee, arms) => {
                for arm in arms.iter_mut() {
                    self.fin_pat(&mut arm.pat, arm.body.pos)?;
                }
                let matched = self.st.zonk(&scrutinee.ty, false);
                super::cover::check(self.env, &matched, arms, pos)?;
            }
            TKind::Fun(params, _) => {
                for (_, ty) in params {
                    self.fin_ty(ty, pos)?;
                }
            }
            TKind::Block(stmts) => {
                for s in stmts {
                    self.fin_stmt(s)?;
                }
            }
            _ => {}
        }
        for child in children(&mut e.kind) {
            self.fin_expr(child)?;
        }
        Ok(())
    }

    /// The types a statement holds outside its expressions.
    fn fin_stmt(&self, s: &mut TStmt) -> R<()> {
        match s {
            TStmt::Let { pat, pos, .. } => self.fin_pat(pat, *pos),
            TStmt::For { var_ty, pos, .. } => self.fin_ty(var_ty, *pos),
            _ => Ok(()),
        }
    }

    fn fin_pat(&self, p: &mut TPat, pos: Pos) -> R<()> {
        match p {
            TPat::Var(_, ty) => self.fin_ty(ty, pos),
            TPat::Int(n, ty) => {
                self.fin_ty(ty, pos)?;
                too_big(*n, ty, pos)
            }
            TPat::Ctor { args, .. } | TPat::Tuple(args) => {
                for a in args {
                    self.fin_pat(a, pos)?;
                }
                Ok(())
            }
            TPat::Wild | TPat::Bool(_) | TPat::Str(_) | TPat::Succ(..) => Ok(()),
        }
    }
}
