//! Types of the core language, as the checker works with them.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    /// Signed 64-bit integer.
    Int,
    /// Unsigned 64-bit integer.
    Nat,
    F64,
    F32,
    Bool,
    Str,
    /// A vector of elements with a length.
    Vec(Box<Ty>, Size),
    /// `Fin n`: a `Nat` below the size. Only the built-in `fin` makes
    /// one, from a vector of that size, so one is always a place in
    /// every vector of that size.
    Fin(Size),
    /// A tuple; the empty tuple is the unit type.
    Tuple(Vec<Ty>),
    /// A declared record or sum type with its type arguments.
    Named(String, Vec<Ty>),
    Fn(Vec<Ty>, Box<Ty>),
    /// `secret T`. Never directly around another `secret`.
    Secret(Box<Ty>),
    /// A type parameter of the declaration it stands in.
    Param(String),
    /// A type the checker has yet to find. None is left in a checked
    /// program.
    Var(u32),
}

/// The length of a vector, as its type states it.
#[derive(Clone, Debug, PartialEq)]
pub enum Size {
    Const(u64),
    /// A size name: a size of the enclosing function, or one brought into
    /// scope by opening a vector.
    Param(String),
    /// `?`: the type does not say.
    Unknown,
    /// A size the checker has yet to find.
    Var(u32),
}

impl Ty {
    pub fn unit() -> Ty {
        Ty::Tuple(Vec::new())
    }

    /// `secret t`, without nesting one `secret` in another.
    pub fn secret(t: Ty) -> Ty {
        match t {
            Ty::Secret(_) => t,
            other => Ty::Secret(Box::new(other)),
        }
    }

    /// The type with each named type parameter and size replaced.
    pub fn subst(&self, tys: &HashMap<String, Ty>, sizes: &HashMap<String, Size>) -> Ty {
        let sub = |t: &Ty| t.subst(tys, sizes);
        match self {
            Ty::Int | Ty::Nat | Ty::F64 | Ty::F32 | Ty::Bool | Ty::Str | Ty::Var(_) => self.clone(),
            Ty::Vec(elem, size) => Ty::Vec(Box::new(sub(elem)), size.subst(sizes)),
            Ty::Fin(size) => Ty::Fin(size.subst(sizes)),
            Ty::Tuple(items) => Ty::Tuple(items.iter().map(sub).collect()),
            Ty::Named(name, args) => Ty::Named(name.clone(), args.iter().map(sub).collect()),
            Ty::Fn(params, ret) => Ty::Fn(params.iter().map(sub).collect(), Box::new(sub(ret))),
            Ty::Secret(inner) => Ty::secret(sub(inner)),
            Ty::Param(name) => tys.get(name).unwrap_or(self).clone(),
        }
    }

    /// Whether `secret` is written anywhere in the type. This does not
    /// look inside declared types: a record with a `secret` field is
    /// found by the checker, which has the declarations.
    pub fn has_secret(&self) -> bool {
        match self {
            Ty::Secret(_) => true,
            Ty::Int
            | Ty::Nat
            | Ty::Fin(_)
            | Ty::F64
            | Ty::F32
            | Ty::Bool
            | Ty::Str
            | Ty::Param(_)
            | Ty::Var(_) => false,
            Ty::Vec(elem, _) => elem.has_secret(),
            Ty::Tuple(items) | Ty::Named(_, items) => items.iter().any(Ty::has_secret),
            Ty::Fn(params, ret) => params.iter().any(Ty::has_secret) || ret.has_secret(),
        }
    }

    /// Whether a value of the type can hold a function: the type is one,
    /// or has one inside it, or names a declared type that has.
    pub fn holds_fn(&self, types: &BTreeMap<String, TypeDef>) -> bool {
        self.holds_fn_in(types, &mut Vec::new())
    }

    /// `seen` is the declared types already being looked into: one that
    /// names itself adds nothing new.
    fn holds_fn_in<'a>(
        &'a self,
        types: &'a BTreeMap<String, TypeDef>,
        seen: &mut Vec<&'a str>,
    ) -> bool {
        let mut any = |items: &'a [Ty]| items.iter().any(|t| t.holds_fn_in(types, seen));
        match self {
            Ty::Fn(..) => true,
            Ty::Int | Ty::Nat | Ty::Fin(_) | Ty::F64 | Ty::F32 | Ty::Bool | Ty::Str => false,
            // What it stands for is among the arguments of the type or
            // the function that binds it.
            Ty::Param(_) | Ty::Var(_) => false,
            Ty::Vec(inner, _) | Ty::Secret(inner) => inner.holds_fn_in(types, seen),
            Ty::Tuple(items) => any(items),
            Ty::Named(name, args) => {
                if any(args) {
                    return true;
                }
                if seen.contains(&name.as_str()) {
                    return false;
                }
                seen.push(name);
                match types.get(name).map(|def| &def.body) {
                    Some(TypeDefBody::Record(fields)) => {
                        fields.iter().any(|(_, t)| t.holds_fn_in(types, seen))
                    }
                    Some(TypeDefBody::Variants(variants)) => variants
                        .iter()
                        .any(|(_, items)| items.iter().any(|t| t.holds_fn_in(types, seen))),
                    None => false,
                }
            }
        }
    }

    /// Whether the type can stand as an argument without parentheses.
    fn is_atom(&self) -> bool {
        match self {
            Ty::Vec(..) | Ty::Fin(_) | Ty::Fn(..) | Ty::Secret(_) => false,
            Ty::Named(_, args) => args.is_empty(),
            _ => true,
        }
    }

    fn fmt_arg(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_atom() {
            write!(f, "{self}")
        } else {
            write!(f, "({self})")
        }
    }

    /// One side of an arrow: a function type there needs parentheses.
    fn fmt_operand(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Fn(..) => write!(f, "({self})"),
            _ => write!(f, "{self}"),
        }
    }
}

/// Written as the source writes types, so the text parses back to the
/// same type. An unknown type or size is written `_`, which does not parse.
impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Int => f.write_str("Int"),
            Ty::Nat => f.write_str("Nat"),
            Ty::F64 => f.write_str("f64"),
            Ty::F32 => f.write_str("f32"),
            Ty::Bool => f.write_str("Bool"),
            Ty::Str => f.write_str("Str"),
            Ty::Fin(size) => write!(f, "Fin {size}"),
            Ty::Vec(elem, size) => {
                f.write_str("Vec ")?;
                elem.fmt_arg(f)?;
                write!(f, " {size}")
            }
            Ty::Tuple(items) => {
                f.write_str("(")?;
                for (i, t) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{t}")?;
                }
                f.write_str(")")
            }
            Ty::Named(name, args) => {
                f.write_str(name)?;
                for a in args {
                    f.write_str(" ")?;
                    a.fmt_arg(f)?;
                }
                Ok(())
            }
            Ty::Fn(params, ret) => {
                for p in params {
                    p.fmt_operand(f)?;
                    f.write_str(" -> ")?;
                }
                ret.fmt_operand(f)
            }
            Ty::Secret(inner) => {
                f.write_str("secret ")?;
                match **inner {
                    Ty::Fn(..) => write!(f, "({inner})"),
                    _ => write!(f, "{inner}"),
                }
            }
            Ty::Param(name) => f.write_str(name),
            Ty::Var(_) => f.write_str("_"),
        }
    }
}

impl Size {
    /// The size with a named size replaced.
    fn subst(&self, sizes: &HashMap<String, Size>) -> Size {
        match self {
            Size::Param(name) => sizes.get(name).unwrap_or(self).clone(),
            other => other.clone(),
        }
    }
}

impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Size::Const(n) => write!(f, "{n}"),
            Size::Param(name) => f.write_str(name),
            Size::Unknown => f.write_str("?"),
            Size::Var(_) => f.write_str("_"),
        }
    }
}

/// A declared type.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeDef {
    pub params: Vec<String>,
    pub body: TypeDefBody,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeDefBody {
    /// Fields in the order declared.
    Record(Vec<(String, Ty)>),
    /// Variants in the order declared, each with the types of its fields.
    Variants(Vec<(String, Vec<Ty>)>),
}

/// The type of a function or primitive. The named type parameters and
/// sizes stand for any type and any size at each use.
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub ty_params: Vec<String>,
    pub size_params: Vec<String>,
    pub params: Vec<Ty>,
    pub ret: Ty,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_of(t: Ty, s: Size) -> Ty {
        Ty::Vec(Box::new(t), s)
    }

    #[test]
    fn display_follows_the_source_syntax() {
        let f = Ty::Fn(vec![Ty::Int], Box::new(Ty::Bool));
        let cases = [
            (Ty::unit(), "()"),
            (Ty::Tuple(vec![Ty::Int, Ty::Str]), "(Int, Str)"),
            (vec_of(Ty::F64, Size::Param("n".into())), "Vec f64 n"),
            (
                vec_of(vec_of(Ty::Nat, Size::Const(3)), Size::Unknown),
                "Vec (Vec Nat 3) ?",
            ),
            (
                Ty::Named("Option".into(), vec![f.clone()]),
                "Option (Int -> Bool)",
            ),
            (Ty::Named("P".into(), vec![]), "P"),
            (
                Ty::Fn(vec![f.clone(), Ty::Param("a".into())], Box::new(f.clone())),
                "(Int -> Bool) -> a -> (Int -> Bool)",
            ),
            (Ty::secret(Ty::F64), "secret f64"),
            (Ty::secret(f.clone()), "secret (Int -> Bool)"),
            (
                vec_of(Ty::secret(Ty::F64), Size::Var(0)),
                "Vec (secret f64) _",
            ),
            (Ty::Var(4), "_"),
        ];
        for (ty, text) in cases {
            assert_eq!(ty.to_string(), text);
        }
    }

    #[test]
    fn secret_does_not_nest() {
        assert_eq!(Ty::secret(Ty::secret(Ty::Int)), Ty::secret(Ty::Int));
    }

    #[test]
    fn subst_replaces_parameters_and_sizes() {
        let tys = HashMap::from([("a".to_string(), Ty::secret(Ty::Int))]);
        let sizes = HashMap::from([("n".to_string(), Size::Const(2))]);
        let a = || Ty::Param("a".into());
        let t = Ty::Fn(
            vec![
                vec_of(a(), Size::Param("n".into())),
                Ty::Tuple(vec![a(), Ty::Param("b".into())]),
                Ty::secret(a()),
                vec_of(Ty::Var(1), Size::Param("m".into())),
            ],
            Box::new(Ty::Named("Option".into(), vec![a()])),
        );
        assert_eq!(
            t.subst(&tys, &sizes).to_string(),
            "Vec (secret Int) 2 -> (secret Int, b) -> secret Int -> Vec _ m -> Option (secret Int)"
        );
    }

    #[test]
    fn has_secret_looks_inside() {
        let s = Ty::secret(Ty::Int);
        assert!(s.has_secret());
        assert!(vec_of(s.clone(), Size::Unknown).has_secret());
        assert!(Ty::Tuple(vec![Ty::Int, s.clone()]).has_secret());
        assert!(Ty::Fn(vec![s.clone()], Box::new(Ty::Int)).has_secret());
        assert!(Ty::Fn(vec![Ty::Int], Box::new(s)).has_secret());
        assert!(!Ty::Fn(vec![Ty::Int], Box::new(Ty::Param("a".into()))).has_secret());
        assert!(!Ty::Named("P".into(), vec![Ty::Var(0), Ty::Str]).has_secret());
    }
}
