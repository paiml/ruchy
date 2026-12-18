//! The built-in types and functions, as the checker sees them. This is
//! the starting set; the full prelude over aprender comes with the
//! interpreter.
//!
//! A built-in whose type has a bare type variable must treat values of
//! that type as opaque: it may move and copy them, never inspect them.
//! `secret` values pass through such functions. No built-in here takes a
//! value out of `secret`: the two that do, `declassify` to a named sink
//! and `secret.matches`, come with the MCP layer that owns the sink.

use crate::ast::TyExpr;
use crate::check::{Names, Resolver};
use crate::lex::Pos;
use crate::parse::parse_type;
use crate::types::Scheme;
use crate::Error;
use std::collections::{BTreeMap, HashMap};

/// Declared before the program's own types.
pub(crate) const TYPES: &str = "type Option a := | None | Some a\n\
                                type Result a e := | Ok a | Err e\n";

/// Each built-in function with its type. A lower-case name is a type
/// variable, or a size where it stands as the length of a `Vec`.
pub(crate) const PRIMS: &[(&str, &str)] = &[
    ("sum", "Vec f64 ? -> f64"),
    ("map", "(a -> b) -> Vec a n -> Vec b n"),
    ("fold", "(b -> a -> b) -> b -> Vec a ? -> b"),
    ("zeros", "Nat -> Vec f64 ?"),
    ("int_to_f64", "Int -> f64"),
];

pub(crate) fn prims(arity: &BTreeMap<String, usize>) -> Result<HashMap<String, Scheme>, Error> {
    let mut out = HashMap::new();
    for (name, text) in PRIMS {
        out.insert((*name).to_string(), scheme_of(text, arity)?);
    }
    Ok(out)
}

/// Reads the type of a built-in function.
pub(crate) fn scheme_of(text: &str, arity: &BTreeMap<String, usize>) -> Result<Scheme, Error> {
    let (params, ret) = match parse_type(text)? {
        TyExpr::Fn(params, ret) => (params, *ret),
        other => (Vec::new(), other),
    };
    let (mut ty_params, mut size_params) = (Vec::new(), Vec::new());
    let mut r = Resolver {
        arity,
        ty_params: Names::Open(&mut ty_params),
        sizes: Names::Open(&mut size_params),
        pos: Pos::default(),
    };
    let params = params
        .iter()
        .map(|t| r.ty(t))
        .collect::<Result<Vec<_>, _>>()?;
    let ret = r.ty(&ret)?;
    if let Some(both) = ty_params.iter().find(|p| size_params.contains(p)) {
        return Err(Error::at(
            Pos::default(),
            format!("`{both}` is used as a type and as a size"),
        ));
    }
    Ok(Scheme {
        ty_params,
        size_params,
        params,
        ret,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arity() -> BTreeMap<String, usize> {
        BTreeMap::from([("Option".to_string(), 1)])
    }

    #[test]
    fn every_builtin_reads_and_prints_back() {
        let all = prims(&arity()).unwrap();
        assert_eq!(all.len(), PRIMS.len());
        for (name, text) in PRIMS {
            let s = &all[*name];
            let shown = crate::types::Ty::Fn(s.params.clone(), Box::new(s.ret.clone()));
            assert_eq!(&shown.to_string(), text, "{name}");
        }
        let map = &all["map"];
        assert_eq!(map.ty_params, ["a", "b"]);
        assert_eq!(map.size_params, ["n"]);
    }

    #[test]
    fn a_type_without_an_arrow_is_a_constant() {
        let s = scheme_of("Option a", &arity()).unwrap();
        assert!(s.params.is_empty());
        assert_eq!(s.ret.to_string(), "Option a");
    }

    #[test]
    fn bad_builtin_types_are_refused() {
        let err = |text: &str| scheme_of(text, &arity()).unwrap_err().msg;
        assert!(err("Vec a a").contains("as a type and as a size"));
        assert!(err("a -> Vec n n").contains("as a type and as a size"));
        assert!(err("Nope a").contains("unknown type `Nope`"));
        assert!(err("a -> Nope").contains("unknown type `Nope`"));
        assert!(scheme_of("a ->", &arity()).is_err());
    }
}
