//! A second count of the places of a program that can fault, made from
//! the printed IR and not from the IR itself.
//!
//! `oblige` walks the operations and lists an obligation for each place
//! that can fault; the Rust emitter leaves a check out only where an
//! obligation is proven. A place `oblige` passed over would be a check
//! nobody listed. This module reads the text `ruchy ir` prints, line by
//! line, knows nothing of how operations nest, and shares no code with
//! `oblige`, `vc` or the emitter. `transpile` stops when it counts more
//! places of some kind in a function than there are obligations.
//!
//! It is a count: it does not say that an obligation is of the right
//! place, and both counts read the same list of built-ins.

use crate::oblige::{Kind, Obligation};
use std::collections::BTreeMap;

/// The kinds of place, as this count tells them apart.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Class {
    /// A function declared `total`.
    End,
    /// A `requires` or an `ensures`.
    Contract,
    Index,
    /// Arithmetic on `Int` or `Nat`.
    Arithmetic,
    /// A call of a built-in that has a precondition.
    BuiltIn,
}

impl Class {
    fn name(self) -> &'static str {
        match self {
            Class::End => "`total` functions",
            Class::Contract => "contracts",
            Class::Index => "indexes",
            Class::Arithmetic => "arithmetic results",
            Class::BuiltIn => "calls of a built-in",
        }
    }

    fn of(kind: Kind) -> Class {
        match kind {
            Kind::Ends => Class::End,
            Kind::Requires | Kind::Ensures => Class::Contract,
            Kind::Index => Class::Index,
            Kind::Add | Kind::Sub | Kind::Mul | Kind::Neg | Kind::Div | Kind::Rem => {
                Class::Arithmetic
            }
            Kind::Prim => Class::BuiltIn,
        }
    }
}

/// How many places of each class each function has.
pub type Count = BTreeMap<(String, Class), usize>;

/// The name of the function a line of the printed IR starts, if it
/// starts one, and whether it is `total`.
fn header(line: &str) -> Option<(&str, bool)> {
    let total = line.starts_with("total ");
    let rest = line.strip_prefix("total ").unwrap_or(line);
    let rest = rest.strip_prefix("tool ").unwrap_or(rest);
    let (name, _) = rest.strip_prefix("fn ")?.split_once('(')?;
    Some((name, total))
}

/// The class of the place an indented line of the printed IR is, if it
/// is one.
fn class(line: &str) -> Option<Class> {
    let line = line.trim_start();
    if line.starts_with("holds ") {
        return Some(Class::Contract);
    }
    let (written, by) = line.split_once(" = ")?;
    let ty = written.split_once(": ")?.1;
    let ty = ty.strip_prefix("secret ").unwrap_or(ty);
    let mut words = by.split(' ');
    match words.next()? {
        "index" | "setindex" => Some(Class::Index),
        "add" | "sub" | "mul" | "div" | "rem" | "neg" if ty == "Int" || ty == "Nat" => {
            Some(Class::Arithmetic)
        }
        "prim" | "primref" => {
            let name = words.next()?;
            if name == "fin" {
                Some(Class::Index)
            } else if crate::prelude::APRENDER.iter().any(|e| e.name == name) {
                Some(Class::BuiltIn)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The places of the program whose printed IR is `dump`.
pub fn count(dump: &str) -> Count {
    let mut found = Count::new();
    let mut func: Option<&str> = None;
    for line in dump.lines() {
        let place = if line.starts_with(' ') {
            class(line)
        } else {
            let head = header(line);
            func = head.map(|(name, _)| name);
            head.and_then(|(_, total)| total.then_some(Class::End))
        };
        if let (Some(func), Some(place)) = (func, place) {
            *found.entry((func.to_string(), place)).or_default() += 1;
        }
    }
    found
}

/// Nothing, when no function of the program printed as `dump` has more
/// places of a class than `found` has obligations of it; or the first
/// that has.
pub fn check(dump: &str, found: &[Obligation]) -> Result<(), String> {
    let mut listed = Count::new();
    for o in found {
        *listed
            .entry((o.func.clone(), Class::of(o.kind)))
            .or_default() += 1;
    }
    for ((func, class), places) in count(dump) {
        let obligations = listed.get(&(func.clone(), class)).copied().unwrap_or(0);
        if places > obligations {
            return Err(format!(
                "`{func}` has {places} {} that can fault and {obligations} obligations for them",
                class.name()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Module;

    fn module(src: &str) -> Module {
        let program = crate::parse::parse(src).expect("parses");
        crate::lower::lower(&crate::check::check(&program).expect("checks"))
    }

    fn places(src: &str) -> Vec<(String, Class, usize)> {
        let found = count(&module(src).dump());
        found.into_iter().map(|((f, c), n)| (f, c, n)).collect()
    }

    #[test]
    fn a_line_is_read_for_its_place() {
        assert_eq!(
            header("total fn at(r0: Vec Int 3, r1: Nat) -> Int"),
            Some(("at", true))
        );
        assert_eq!(
            header("tool fn add(r0: Int) -> Int [net]"),
            Some(("add", false))
        );
        assert_eq!(header("type Option a = | None | Some (a)"), None);
        assert_eq!(class("  r4: Int = index r0 r1"), Some(Class::Index));
        assert_eq!(
            class("    r4: Vec Int 3 = setindex r0 r1 r2"),
            Some(Class::Index)
        );
        assert_eq!(class("  r15: Fin 3 = prim fin r13 r14"), Some(Class::Index));
        assert_eq!(class("  r1: Nat = sub r0 r0"), Some(Class::Arithmetic));
        assert_eq!(class("  r1: secret Int = neg r0"), Some(Class::Arithmetic));
        assert_eq!(class("  r1: f64 = add r0 r0"), None);
        assert_eq!(class("  r1: Bool = lt r0 r0"), None);
        assert_eq!(class("  holds r3"), Some(Class::Contract));
        assert_eq!(class("  ret r3"), None);
        assert_eq!(class("  r1: Nat = prim len r0"), None);
        let built_in = crate::prelude::APRENDER[0].name;
        assert_eq!(
            class(&format!("  r1: f64 = prim {built_in} r0")),
            Some(Class::BuiltIn)
        );
        assert_eq!(
            class(&format!("  r1: f64 = primref {built_in}")),
            Some(Class::BuiltIn)
        );
    }

    const NESTED: &str = "total def at (v : Vec Int 3) (i : Nat) : Int requires i + 1 < 4 := v[i]\n\
                          def main : Int :=\n  let mut s := 0\n  for i in 0..3 do\n    \
                          if i < 2 then\n      s := s + [1, 2, 3][i] * 2\n    else\n      s := s - 1\n  s\n";

    #[test]
    fn places_are_counted_wherever_they_nest() {
        let at = |c, n| ("at".to_string(), c, n);
        let main = |c, n| ("main".to_string(), c, n);
        assert_eq!(
            places(NESTED),
            [
                at(Class::End, 1),
                at(Class::Contract, 1),
                at(Class::Index, 1),
                at(Class::Arithmetic, 1),
                main(Class::Index, 1),
                main(Class::Arithmetic, 3),
            ]
        );
    }

    /// The two counts agree on programs of every construct that can
    /// fault, and an obligation taken away is noticed, whichever it is.
    #[test]
    fn an_obligation_that_is_missing_is_noticed() {
        let module = module(NESTED);
        let dump = module.dump();
        let found = crate::oblige::all(&module, &[]);
        assert_eq!(check(&dump, &found), Ok(()));
        assert_eq!(found.len(), count(&dump).values().sum::<usize>());
        for gone in 0..found.len() {
            let mut fewer = found.clone();
            fewer.remove(gone);
            assert!(check(&dump, &fewer).is_err(), "{}", found[gone]);
        }
        let mut fewer = found.clone();
        fewer.retain(|o| !(o.func == "main" && o.kind == Kind::Index));
        assert_eq!(
            check(&dump, &fewer),
            Err("`main` has 1 indexes that can fault and 0 obligations for them".to_string())
        );
    }

    /// A `total` function not proven to end has an obligation and is
    /// printed without `total`: more obligations than places is allowed.
    #[test]
    fn more_obligations_than_places_is_allowed() {
        let module = module("def main : Int := 1\n");
        let found = crate::oblige::all(&module, &["main".to_string()]);
        assert_eq!(found.len(), 1);
        assert_eq!(check(&module.dump(), &found), Ok(()));
    }
}
