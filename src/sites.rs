//! A second count of the places of a program that can fault, made from
//! the printed IR and not from the IR itself.
//!
//! `oblige` walks the operations and lists an obligation for each place
//! that can fault; the Rust emitter leaves a check out only where an
//! obligation is proven. A place `oblige` passed over would be a check
//! nobody listed. This module reads the text `ruchy ir` prints, line by
//! line, knows nothing of how operations nest, and walks no IR: of
//! `oblige` it takes the names of the kinds and the list it is compared
//! with, and of `vc` and the emitter nothing. `transpile` stops when it counts more
//! places of some kind in a function than there are obligations.
//!
//! It is a count: it does not say that an obligation is of the right
//! place, and both counts read the same list of built-ins. It trusts
//! the printer: an operation `ruchy ir` did not print is not counted.

use crate::oblige::{Kind, Obligation};
use crate::ordered::Map;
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

/// The types of the registers of the function being read, by name. The
/// printed IR gives the type of a register where it is first written
/// and in the header, and not again. Kept are the types in the header,
/// of a `for` and on lines that write with `=`. That of an `ensures` is
/// not: its register is taken to be one that can fault.
type Types<'a> = Map<&'a str, &'a str>;

/// The name of the function a line of the printed IR starts, if it
/// starts one, and whether it is `total`. The types of its parameters
/// are put in `types`.
fn header<'a>(line: &'a str, types: &mut Types<'a>) -> Option<(&'a str, bool)> {
    let total = line.starts_with("total ");
    let rest = line.strip_prefix("total ").unwrap_or(line);
    let rest = rest.strip_prefix("tool ").unwrap_or(rest);
    let (name, rest) = rest.strip_prefix("fn ")?.split_once('(')?;
    types.clear();
    let params = &rest[..closing(rest)];
    // A type may hold `, ` itself: a parameter starts where a register
    // and a colon do.
    let mut last: Option<&str> = None;
    for part in params.split(", ") {
        match part.split_once(": ") {
            Some((reg, ty)) if register(reg) => {
                types.insert(reg, ty);
                last = Some(reg);
            }
            // A type with a comma in it has no arithmetic: the rest of
            // it is not needed.
            _ => {
                if let Some(reg) = last {
                    types.insert(reg, "");
                }
            }
        }
    }
    Some((name, total))
}

/// Where the bracket opened just before `rest` closes: a type of a
/// parameter, or the type returned, may hold brackets of its own. The
/// length of `rest` when it does not close.
fn closing(rest: &str) -> usize {
    let mut depth = 0usize;
    for (at, c) in rest.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            ')' => return at,
            _ => {}
        }
    }
    rest.len()
}

/// Whether `word` is the name of a register: `r` and a number.
fn register(word: &str) -> bool {
    word.strip_prefix('r')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The class of the place an indented line of the printed IR is, if it
/// is one. A type the line gives is put in `types`.
fn class<'a>(line: &'a str, types: &mut Types<'a>) -> Option<Class> {
    let line = line.trim_start();
    if line.starts_with("holds ") {
        return Some(Class::Contract);
    }
    if let Some((reg, rest)) = line.strip_prefix("for ").and_then(|l| l.split_once(": ")) {
        types.insert(reg, rest.split(" in").next().unwrap_or(rest));
        return None;
    }
    let (written, by) = line.split_once(" = ")?;
    let reg = match written.split_once(": ") {
        Some((reg, ty)) => {
            types.insert(reg, ty);
            reg
        }
        None => written,
    };
    let mut words = by.split(' ');
    match words.next()? {
        "index" | "setindex" => Some(Class::Index),
        "add" | "sub" | "mul" | "div" | "rem" | "neg" => {
            // Only a float is known not to fault. A type never given, or
            // one not known here, counts: too many places stop
            // `transpile`, too few would not.
            let ty = types.get(reg).copied().unwrap_or("");
            let ty = ty.strip_prefix("secret ").unwrap_or(ty);
            // On a vector it is done to each element.
            let of = ty.strip_prefix("Vec ");
            let ty = of.map_or(ty, |of| of.split(' ').next().unwrap_or(of));
            (ty != "f64" && ty != "f32").then_some(Class::Arithmetic)
        }
        "prim" | "primref" if words.clone().next() == Some("fin") => Some(Class::Index),
        "prim" | "primref" => {
            let name = words.next()?;
            let known = crate::prelude::APRENDER.iter().any(|e| e.name == name);
            known.then_some(Class::BuiltIn)
        }
        _ => None,
    }
}

/// The places of the program whose printed IR is `dump`.
pub fn count(dump: &str) -> Count {
    let mut found = Count::new();
    let mut types = Types::new();
    let mut func: Option<&str> = None;
    for line in dump.lines() {
        let place = if line.starts_with(' ') {
            class(line, &mut types)
        } else {
            let head = header(line, &mut types);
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

    fn read(line: &str) -> Option<Class> {
        class(line, &mut Types::new())
    }

    #[test]
    fn a_line_is_read_for_its_place() {
        let mut types = Types::new();
        let head = "total fn at(r0: Vec (Int, f64) 3, r1: Nat, r2: f64) -> Int";
        assert_eq!(header(head, &mut types), Some(("at", true)));
        assert_eq!(types.get("r1"), Some(&"Nat"));
        assert_eq!(types.get("r2"), Some(&"f64"));
        assert_eq!(types.get("r0"), Some(&""));
        // A register written again has no type on its line: the type
        // is the one given before.
        assert_eq!(
            class("  r1 = sub r1 r1", &mut types),
            Some(Class::Arithmetic)
        );
        assert_eq!(class("  r2 = add r2 r2", &mut types), None);
        assert_eq!(
            class("  r0 = setindex r0 r1 r1", &mut types),
            Some(Class::Index)
        );
        assert_eq!(
            class("  r9 = mul r1 r1", &mut types),
            Some(Class::Arithmetic)
        );
        // Brackets in the type of a parameter and in the type returned.
        let over = "fn over(r0: (Int -> Int) -> Int, r1: Nat) -> (Int -> Int) -> Int";
        assert_eq!(header(over, &mut types), Some(("over", false)));
        assert_eq!(types.get("r1"), Some(&"Nat"));
        assert_eq!(types.get("r0"), Some(&"(Int -> Int) -> Int"));
        assert_eq!(closing("r0: Int"), 7);
        let tool = "tool fn add(r0: Int) -> Int [net]";
        assert_eq!(header(tool, &mut types), Some(("add", false)));
        assert_eq!(types.get("r1"), None);
        assert_eq!(
            header("type Option a = | None | Some (a)", &mut types),
            None
        );
        assert_eq!(read("  r4: Int = index r0 r1"), Some(Class::Index));
        assert_eq!(
            read("    r4: Vec Int 3 = setindex r0 r1 r2"),
            Some(Class::Index)
        );
        assert_eq!(read("  r15: Fin 3 = prim fin r13 r14"), Some(Class::Index));
        assert_eq!(read("  r1: Nat = sub r0 r0"), Some(Class::Arithmetic));
        assert_eq!(read("  r1: secret Int = neg r0"), Some(Class::Arithmetic));
        assert_eq!(read("  r1: f64 = add r0 r0"), None);
        assert_eq!(read("  r1: Vec f64 3 = add r0 r0"), None);
        assert_eq!(read("  r1: Vec Int 3 = add r0 r0"), Some(Class::Arithmetic));
        // A type this file does not know, and one that was never given.
        assert_eq!(read("  r1: Word = add r0 r0"), Some(Class::Arithmetic));
        assert_eq!(read("  r1 = add r0 r0"), Some(Class::Arithmetic));
        // The register of a `for` has the type stated there.
        assert_eq!(class("  for r7: f64 in r0 r1", &mut types), None);
        assert_eq!(class("    r7 = add r7 r7", &mut types), None);
        assert_eq!(class("  for r8: Nat in r0 r1", &mut types), None);
        assert_eq!(
            class("    r8 = add r8 r8", &mut types),
            Some(Class::Arithmetic)
        );
        assert_eq!(class("  for r7 in r0 r1", &mut types), None);
        assert_eq!(types.get("r7"), Some(&"f64"));
        assert_eq!(read("  r1: Bool = lt r0 r0"), None);
        assert_eq!(read("  holds r3"), Some(Class::Contract));
        assert_eq!(read("  ret r3"), None);
        assert_eq!(read("  r1: Nat = prim len r0"), None);
        assert_eq!(read("  r1: Int = primref fin"), Some(Class::Index));
        assert_eq!(read("  r1: Int = primref nat"), None);
        let built_in = crate::prelude::APRENDER[0].name;
        assert_eq!(
            read(&format!("  r1: f64 = prim {built_in} r0")),
            Some(Class::BuiltIn)
        );
        assert_eq!(
            read(&format!("  r1: f64 = primref {built_in}")),
            Some(Class::BuiltIn)
        );
    }

    /// Registers written again: an element replaced in the same vector,
    /// a sum kept in a name, the result of an `if` written in each arm,
    /// and a float that is not a place.
    const AGAIN: &str = "def bump (x : Int) (f : f64) (v : Vec Int 3) : Vec Int 3 :=\n  \
                         let mut w := v\n  let mut y := x\n  let mut g := f\n  w[0] := 9\n  \
                         y := y + 1\n  g := g + 1.0\n  \
                         w[1] := if y > 2 then y * 2 else y - 1\n  w\n\
                         def main : Int := (bump 1 0.5 [1, 2, 3])[0]\n";

    #[test]
    fn a_register_written_again_is_counted() {
        let module = module(AGAIN);
        let dump = module.dump();
        assert!(dump.contains("\n  r3 = setindex r3 "), "{dump}");
        let found = crate::oblige::all(&module, &[]);
        let bump = |c| count(&dump).get(&("bump".to_string(), c)).copied();
        assert_eq!(
            (bump(Class::Index), bump(Class::Arithmetic)),
            (Some(2), Some(3))
        );
        assert_eq!(found.len(), count(&dump).values().sum::<usize>());
        for gone in 0..found.len() {
            let mut fewer = found.clone();
            fewer.remove(gone);
            assert!(check(&dump, &fewer).is_err(), "{}", found[gone]);
        }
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
