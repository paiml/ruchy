//! Patterns, in `match` arms and in `let`.

use super::{Fx, R};
use crate::ast::Pattern;
use crate::lex::Pos;
use crate::typed::TPat;
use crate::types::Ty;
use crate::Error;
use std::collections::HashMap;

pub(crate) struct PatCx {
    /// Where errors are reported: patterns carry no position.
    pub pos: Pos,
    /// Where the locals bound by this pattern start.
    pub mark: usize,
    /// Whether the pattern may fail to match: yes in `match`, no in `let`.
    pub can_fail: bool,
    pub mutable: bool,
}

impl Fx<'_> {
    pub(crate) fn match_pattern(&mut self, p: &Pattern, ty: &Ty, pos: Pos) -> R<TPat> {
        let cx = PatCx {
            pos,
            mark: self.locals.len(),
            can_fail: true,
            mutable: false,
        };
        self.pattern(p, ty, &cx)
    }

    /// Checks the pattern against a value of type `ty` and brings its
    /// names into scope.
    pub(crate) fn pattern(&mut self, p: &Pattern, ty: &Ty, cx: &PatCx) -> R<TPat> {
        match p {
            Pattern::Wild => Ok(TPat::Wild),
            Pattern::Var(name) => {
                self.bind_new(name, ty.clone(), cx)?;
                Ok(TPat::Var(name.clone(), ty.clone()))
            }
            Pattern::Tuple(items) => {
                let tys: Vec<Ty> = items.iter().map(|_| self.st.fresh()).collect();
                let what = format!("a pattern for a tuple of {}", items.len());
                self.pat_unify(ty, &Ty::Tuple(tys.clone()), &what, cx)?;
                let mut out = Vec::new();
                for (item, t) in items.iter().zip(&tys) {
                    out.push(self.pattern(item, t, cx)?);
                }
                Ok(TPat::Tuple(out))
            }
            _ if !cx.can_fail => Err(Error::at(
                cx.pos,
                "this pattern can fail to match; use `match`",
            )),
            Pattern::Int(n) => {
                let lit = self.st.fresh_int();
                self.pat_unify(ty, &lit, "an integer pattern", cx)?;
                Ok(TPat::Int(*n, ty.clone()))
            }
            Pattern::Bool(b) => {
                self.pat_unify(ty, &Ty::Bool, "a Bool pattern", cx)?;
                Ok(TPat::Bool(*b))
            }
            Pattern::Str(s) => {
                self.pat_unify(ty, &Ty::Str, "a Str pattern", cx)?;
                Ok(TPat::Str(s.clone()))
            }
            Pattern::Succ(name, k) => {
                self.pat_unify(ty, &Ty::Nat, "a `k + 1` pattern", cx)?;
                self.bind_new(name, Ty::Nat, cx)?;
                Ok(TPat::Succ(name.clone(), *k))
            }
            Pattern::Ctor(name, args) => self.ctor_pattern(name, args, ty, cx),
        }
    }

    fn ctor_pattern(&mut self, name: &str, args: &[Pattern], ty: &Ty, cx: &PatCx) -> R<TPat> {
        let env = self.env;
        let Some(info) = env.ctors.get(name) else {
            return Err(Error::at(cx.pos, format!("unknown constructor `{name}`")));
        };
        let targs: Vec<Ty> = info.params.iter().map(|_| self.st.fresh()).collect();
        let whole = Ty::Named(info.ty.clone(), targs.clone());
        self.pat_unify(ty, &whole, &format!("the constructor `{name}`"), cx)?;
        if args.len() != info.fields.len() {
            return Err(Error::at(
                cx.pos,
                format!(
                    "constructor `{name}` takes {} fields, found {}",
                    info.fields.len(),
                    args.len()
                ),
            ));
        }
        let by_name: HashMap<String, Ty> = info.params.iter().cloned().zip(targs).collect();
        let mut out = Vec::new();
        for (arg, field) in args.iter().zip(&info.fields) {
            out.push(self.pattern(arg, &field.subst(&by_name, &HashMap::new()), cx)?);
        }
        Ok(TPat::Ctor {
            ty: info.ty.clone(),
            index: info.index,
            args: out,
        })
    }

    fn pat_unify(&mut self, ty: &Ty, want: &Ty, what: &str, cx: &PatCx) -> R<()> {
        if self.st.unify(ty, want).is_ok() {
            return Ok(());
        }
        let shown = self.show(ty);
        Err(Error::at(
            cx.pos,
            format!("{what} cannot match a value of type {shown}"),
        ))
    }

    fn bind_new(&mut self, name: &str, ty: Ty, cx: &PatCx) -> R<()> {
        if self.locals[cx.mark..].iter().any(|l| l.name == name) {
            return Err(Error::at(
                cx.pos,
                format!("`{name}` is bound twice in one pattern"),
            ));
        }
        self.bind(name, ty, cx.mutable);
        Ok(())
    }
}
