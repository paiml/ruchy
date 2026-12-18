//! Unknown types and sizes, and unification over them.

use crate::types::{Scheme, Size, Ty};
use std::collections::HashMap;

enum Slot {
    /// Not known yet. `int` marks the type of an integer literal, which
    /// can only become `Int` or `Nat`.
    Free {
        int: bool,
    },
    Bound(Ty),
}

/// The two types did not unify.
#[derive(Debug, PartialEq)]
pub(crate) struct Mismatch;

#[derive(Default)]
pub(crate) struct Store {
    tys: Vec<Slot>,
    sizes: Vec<Option<Size>>,
}

impl Store {
    pub(crate) fn fresh(&mut self) -> Ty {
        self.tys.push(Slot::Free { int: false });
        Ty::Var(self.tys.len() as u32 - 1)
    }

    /// The type of an integer literal.
    pub(crate) fn fresh_int(&mut self) -> Ty {
        self.tys.push(Slot::Free { int: true });
        Ty::Var(self.tys.len() as u32 - 1)
    }

    pub(crate) fn fresh_size(&mut self) -> Size {
        self.sizes.push(None);
        Size::Var(self.sizes.len() as u32 - 1)
    }

    /// The type with its outermost variable followed to what it stands for.
    pub(crate) fn shallow(&self, t: &Ty) -> Ty {
        let mut t = t;
        while let Ty::Var(v) = t {
            match &self.tys[*v as usize] {
                Slot::Bound(next) => t = next,
                Slot::Free { .. } => break,
            }
        }
        t.clone()
    }

    pub(crate) fn shallow_size(&self, s: &Size) -> Size {
        let mut s = s;
        while let Size::Var(v) = s {
            match &self.sizes[*v as usize] {
                Some(next) => s = next,
                None => break,
            }
        }
        s.clone()
    }

    /// The type with every known variable replaced. With `default_int`,
    /// the unknown type of an integer literal is written as `Int`.
    pub(crate) fn zonk(&self, t: &Ty, default_int: bool) -> Ty {
        let z = |t: &Ty| self.zonk(t, default_int);
        match self.shallow(t) {
            Ty::Var(v) => match self.tys[v as usize] {
                Slot::Free { int: true } if default_int => Ty::Int,
                _ => Ty::Var(v),
            },
            Ty::Vec(elem, size) => Ty::Vec(Box::new(z(&elem)), self.shallow_size(&size)),
            Ty::Tuple(items) => Ty::Tuple(items.iter().map(z).collect()),
            Ty::Named(name, args) => Ty::Named(name, args.iter().map(z).collect()),
            Ty::Fn(params, ret) => Ty::Fn(params.iter().map(z).collect(), Box::new(z(&ret))),
            Ty::Secret(inner) => Ty::secret(z(&inner)),
            other => other,
        }
    }

    /// Makes every integer literal whose type is still open an `Int`.
    pub(crate) fn default_ints(&mut self) {
        for slot in &mut self.tys {
            if let Slot::Free { int: true } = slot {
                *slot = Slot::Bound(Ty::Int);
            }
        }
    }

    /// A use of the scheme: its parameter types and result type with a
    /// fresh unknown for each type parameter and each size.
    pub(crate) fn instantiate(&mut self, scheme: &Scheme) -> (Vec<Ty>, Ty) {
        let tys: HashMap<String, Ty> = scheme
            .ty_params
            .iter()
            .map(|p| (p.clone(), self.fresh()))
            .collect();
        let sizes: HashMap<String, Size> = scheme
            .size_params
            .iter()
            .map(|p| (p.clone(), self.fresh_size()))
            .collect();
        let params = scheme
            .params
            .iter()
            .map(|t| t.subst(&tys, &sizes))
            .collect();
        (params, scheme.ret.subst(&tys, &sizes))
    }

    pub(crate) fn unify(&mut self, a: &Ty, b: &Ty) -> Result<(), Mismatch> {
        let (a, b) = (self.shallow(a), self.shallow(b));
        match (&a, &b) {
            (Ty::Var(x), Ty::Var(y)) if x == y => Ok(()),
            (Ty::Var(x), _) => self.bind(*x, &b),
            (_, Ty::Var(y)) => self.bind(*y, &a),
            (Ty::Vec(e1, s1), Ty::Vec(e2, s2)) => {
                self.unify(e1, e2)?;
                self.unify_size(s1, s2)
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) => self.unify_all(xs, ys),
            (Ty::Named(n1, xs), Ty::Named(n2, ys)) if n1 == n2 => self.unify_all(xs, ys),
            (Ty::Fn(p1, r1), Ty::Fn(p2, r2)) => {
                self.unify_all(p1, p2)?;
                self.unify(r1, r2)
            }
            (Ty::Secret(x), Ty::Secret(y)) => self.unify(x, y),
            _ if a == b => Ok(()),
            _ => Err(Mismatch),
        }
    }

    fn unify_all(&mut self, xs: &[Ty], ys: &[Ty]) -> Result<(), Mismatch> {
        if xs.len() != ys.len() {
            return Err(Mismatch);
        }
        for (x, y) in xs.iter().zip(ys) {
            self.unify(x, y)?;
        }
        Ok(())
    }

    /// Two sizes are one size. `?` promises nothing about a length, so an
    /// unknown size never becomes `?`: that would let two vectors of
    /// different hidden lengths pass where one length is required.
    /// `?` with `?` is one type, not one length: an operator that needs
    /// equal lengths must refuse `?` itself, as the elementwise ones do.
    pub(crate) fn unify_size(&mut self, a: &Size, b: &Size) -> Result<(), Mismatch> {
        let (a, b) = (self.shallow_size(a), self.shallow_size(b));
        match (&a, &b) {
            _ if a == b => Ok(()),
            (Size::Var(_), Size::Unknown) | (Size::Unknown, Size::Var(_)) => Err(Mismatch),
            (Size::Var(x), _) => {
                self.sizes[*x as usize] = Some(b);
                Ok(())
            }
            (_, Size::Var(y)) => {
                self.sizes[*y as usize] = Some(a);
                Ok(())
            }
            _ => Err(Mismatch),
        }
    }

    /// Whether the type is that of an integer literal, not yet fixed.
    pub(crate) fn is_int(&self, t: &Ty) -> bool {
        match self.shallow(t) {
            Ty::Var(x) => matches!(self.tys[x as usize], Slot::Free { int: true }),
            _ => false,
        }
    }

    /// Gives the free variable `x` the type `t`, which is not `x` itself.
    fn bind(&mut self, x: u32, t: &Ty) -> Result<(), Mismatch> {
        let int = matches!(self.tys[x as usize], Slot::Free { int: true });
        if let Ty::Var(y) = t {
            if int {
                self.tys[*y as usize] = Slot::Free { int: true };
            }
        } else if (int && !matches!(t, Ty::Int | Ty::Nat)) || self.occurs(x, t) {
            return Err(Mismatch);
        }
        self.tys[x as usize] = Slot::Bound(t.clone());
        Ok(())
    }

    fn occurs(&self, x: u32, t: &Ty) -> bool {
        match self.shallow(t) {
            Ty::Var(y) => x == y,
            Ty::Vec(elem, _) => self.occurs(x, &elem),
            Ty::Tuple(items) | Ty::Named(_, items) => items.iter().any(|t| self.occurs(x, t)),
            Ty::Fn(params, ret) => params.iter().any(|t| self.occurs(x, t)) || self.occurs(x, &ret),
            Ty::Secret(inner) => self.occurs(x, &inner),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_of(t: Ty, s: Size) -> Ty {
        Ty::Vec(Box::new(t), s)
    }

    #[test]
    fn variables_take_the_other_side() {
        let mut st = Store::default();
        let (a, b) = (st.fresh(), st.fresh());
        assert_eq!(st.unify(&a, &a), Ok(()));
        assert_eq!(st.unify(&a, &b), Ok(()));
        assert_eq!(st.unify(&Ty::Str, &b), Ok(()));
        assert_eq!(st.zonk(&a, false), Ty::Str);
        assert_eq!(st.unify(&a, &Ty::Int), Err(Mismatch));
    }

    #[test]
    fn structures_unify_part_by_part() {
        let mut st = Store::default();
        let (a, b, s) = (st.fresh(), st.fresh(), st.fresh_size());
        let left = Ty::Fn(
            vec![vec_of(a.clone(), s.clone()), Ty::Tuple(vec![b.clone()])],
            Box::new(Ty::Named("Option".into(), vec![a.clone()])),
        );
        let right = Ty::Fn(
            vec![vec_of(Ty::F64, Size::Const(3)), Ty::Tuple(vec![Ty::Bool])],
            Box::new(Ty::Named("Option".into(), vec![Ty::F64])),
        );
        assert_eq!(st.unify(&left, &right), Ok(()));
        assert_eq!(st.zonk(&left, false), right);
        let sec = Ty::secret(st.fresh());
        assert_eq!(st.unify(&sec, &Ty::secret(Ty::Nat)), Ok(()));
        assert_eq!(st.zonk(&sec, false), Ty::secret(Ty::Nat));
    }

    #[test]
    fn different_shapes_do_not_unify() {
        let mut st = Store::default();
        let pairs = [
            (Ty::Int, Ty::Nat),
            (Ty::Tuple(vec![Ty::Int]), Ty::Tuple(vec![])),
            (Ty::Named("A".into(), vec![]), Ty::Named("B".into(), vec![])),
            (Ty::Param("a".into()), Ty::Param("b".into())),
            (Ty::secret(Ty::Int), Ty::Int),
            (
                Ty::Fn(vec![Ty::Int], Box::new(Ty::Int)),
                Ty::Fn(vec![], Box::new(Ty::Int)),
            ),
            (
                vec_of(Ty::Int, Size::Const(1)),
                vec_of(Ty::Int, Size::Const(2)),
            ),
            (
                vec_of(Ty::Int, Size::Param("n".into())),
                vec_of(Ty::Int, Size::Unknown),
            ),
        ];
        for (a, b) in pairs {
            assert_eq!(st.unify(&a, &b), Err(Mismatch), "{a} and {b}");
        }
        assert_eq!(
            st.unify(&Ty::Param("a".into()), &Ty::Param("a".into())),
            Ok(())
        );
    }

    #[test]
    fn a_type_cannot_contain_itself() {
        let mut st = Store::default();
        let a = st.fresh();
        for t in [
            vec_of(a.clone(), Size::Unknown),
            Ty::Tuple(vec![a.clone()]),
            Ty::Fn(vec![a.clone()], Box::new(Ty::Int)),
            Ty::Fn(vec![], Box::new(a.clone())),
            Ty::secret(a.clone()),
        ] {
            assert_eq!(st.unify(&a, &t), Err(Mismatch), "{t}");
        }
    }

    #[test]
    fn integer_literals_become_int_or_nat_only() {
        let mut st = Store::default();
        let (i, j, k) = (st.fresh_int(), st.fresh_int(), st.fresh_int());
        assert_eq!(st.unify(&i, &Ty::F64), Err(Mismatch));
        assert_eq!(st.unify(&i, &Ty::Nat), Ok(()));
        // The mark moves to a plain variable the literal is unified with.
        let a = st.fresh();
        assert_eq!(st.unify(&j, &a), Ok(()));
        assert_eq!(st.unify(&a, &Ty::Str), Err(Mismatch));
        assert_eq!(st.zonk(&a, true), Ty::Int);
        assert!(matches!(st.zonk(&a, false), Ty::Var(_)));
        st.default_ints();
        assert_eq!(st.zonk(&j, false), Ty::Int);
        assert_eq!(st.zonk(&k, false), Ty::Int);
        assert_eq!(st.zonk(&i, false), Ty::Nat);
    }

    #[test]
    fn sizes() {
        let mut st = Store::default();
        let (s, t, u) = (st.fresh_size(), st.fresh_size(), st.fresh_size());
        assert_eq!(st.unify_size(&s, &t), Ok(()));
        assert_eq!(st.unify_size(&Size::Const(4), &t), Ok(()));
        assert_eq!(st.shallow_size(&s), Size::Const(4));
        assert_eq!(st.unify_size(&s, &Size::Const(5)), Err(Mismatch));
        assert_eq!(st.unify_size(&u, &Size::Unknown), Err(Mismatch));
        assert_eq!(st.unify_size(&Size::Unknown, &u), Err(Mismatch));
        assert_eq!(st.unify_size(&Size::Unknown, &Size::Unknown), Ok(()));
        assert_eq!(st.unify_size(&u, &Size::Param("n".into())), Ok(()));
        assert_eq!(st.unify_size(&Size::Param("m".into()), &u), Err(Mismatch));
    }

    #[test]
    fn instantiate_gives_fresh_unknowns_each_time() {
        let mut st = Store::default();
        let scheme = Scheme {
            ty_params: vec!["a".into()],
            size_params: vec!["n".into()],
            params: vec![vec_of(Ty::Param("a".into()), Size::Param("n".into()))],
            ret: Ty::Param("a".into()),
        };
        let (p1, r1) = st.instantiate(&scheme);
        let (p2, r2) = st.instantiate(&scheme);
        assert_eq!(st.unify(&p1[0], &vec_of(Ty::Int, Size::Const(2))), Ok(()));
        assert_eq!(st.unify(&p2[0], &vec_of(Ty::Str, Size::Const(3))), Ok(()));
        assert_eq!(st.zonk(&r1, false), Ty::Int);
        assert_eq!(st.zonk(&r2, false), Ty::Str);
    }
}
