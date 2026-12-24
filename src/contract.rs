//! The pv contract of a program: what `ruchy transpile --out` writes
//! beside the Rust and the Lean file.
//!
//! The contract lists every obligation `prove` lists, in the same
//! order: its id, what it says, whether it is proven or checked as the
//! program runs, and the theorem of the Lean file that states it when
//! one does. The id of an obligation with a theorem is the name of the
//! theorem. Where the Rust leaves a check out it gives that name after
//! `PROOF:`; an entry that is not proven is cited nowhere in the Rust.
//!
//! The file is of pv's kind `schema`. `pv validate` checks its shape
//! and no more: it does not read the Lean file and does not run the
//! Rust. That each entry is true of the program is what the tests of
//! this crate check, not pv.

use crate::ir::{Func, Module};
use crate::oblige::{Kind, Obligation, Status};
use std::fmt::Write as _;

/// The pv whose `validate` takes what is written here: that of the aprender
/// crates in `Cargo.toml`.
pub const PV_VERSION: &str = crate::prelude::APRENDER_VERSION;

/// `text` as a YAML string in double quotes, on one line.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            // What YAML would not take as it stands, or would take as
            // the end of a line.
            c if c.is_control()
                || matches!(
                    c,
                    '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
                ) =>
            {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The id of obligation `number` of function `func`: the name of its
/// theorem when `goal` is its place among the stated ones.
pub fn id(func: usize, number: u32, goal: Option<usize>) -> String {
    match goal {
        Some(goal) => crate::vc::name(func, goal),
        None => format!("ob_{func}_n{number}"),
    }
}

/// The word pv has for an obligation of this kind.
fn word(kind: Kind) -> &'static str {
    match kind {
        Kind::Index | Kind::Add | Kind::Sub | Kind::Mul | Kind::Neg | Kind::Div | Kind::Rem => {
            "bound"
        }
        Kind::Ends => "termination",
        Kind::Requires | Kind::Prim => "precondition",
        Kind::Ensures => "postcondition",
    }
}

/// The name and the types of a function, as its header gives them.
fn header(func: &Func) -> String {
    let mut text = format!("{} :", func.name);
    for param in &func.params {
        let _ = write!(text, " {} ->", func.regs[*param as usize]);
    }
    let _ = write!(text, " {}", func.ret);
    text
}

/// One obligation and the theorem that states it, if one does.
struct Entry<'a> {
    id: String,
    of: &'a Obligation,
    /// What the theorem concludes.
    states: Option<String>,
    theorem: bool,
}

/// The obligations of `module` in the order of `found`, each with its
/// theorem. The theorems of a function are of its last obligations, as
/// in `vc::file`.
///
/// Refused: obligations that are not those of the module, which would
/// give an entry the theorem of another.
fn entries<'a>(module: &Module, found: &'a [Obligation]) -> Result<Vec<Entry<'a>>, String> {
    let contract_thms = crate::vc::contract_theorem_ids(module, found);
    let mut all = Vec::new();
    let mut rest = found;
    for (f, func) in module.fns.iter().enumerate() {
        let goals = crate::vc::goals_in_module(func, module);
        let own = rest.iter().take_while(|o| o.func == func.name).count();
        let (mine, after) = rest.split_at(own);
        rest = after;
        let Some(first) = mine.len().checked_sub(goals.len()) else {
            return Err(format!(
                "`{}` has {} theorems and {} obligations",
                func.name,
                goals.len(),
                mine.len()
            ));
        };
        for (at, of) in mine.iter().enumerate() {
            let goal = at.checked_sub(first).and_then(|g| Some((g, goals.get(g)?)));
            let stated = goal.filter(|(_, goal)| goal.lean.is_some());
            let entry_id = id(f, of.number, stated.map(|(g, _)| g));
            let has_thm = stated.is_some() || contract_thms.contains(&entry_id);
            all.push(Entry {
                id: entry_id,
                of,
                states: stated.and_then(|(_, goal)| goal.states.clone()),
                theorem: has_thm,
            });
        }
    }
    match rest.first() {
        Some(other) => Err(format!(
            "an obligation of `{}` is of no function",
            other.func
        )),
        None => Ok(all),
    }
}

/// What an obligation says, without whether it is proven.
fn says(of: &Obligation) -> String {
    let whole = of.to_string();
    let head = whole
        .rsplit_once(": ")
        .map_or(whole.as_str(), |(head, _)| head);
    head.to_string()
}

/// `path` as one word of a shell.
fn shell(path: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+,:@%=".contains(c);
    if path.chars().all(plain) {
        path.to_string()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// How the entry can be shown false: what is run and what it must give.
fn test(entry: &Entry, file: &str, stem: &str) -> [String; 4] {
    let id = &entry.id;
    let says = says(entry.of);
    let lean = crate::vc::LEAN_VERSION;
    match (entry.of.status, entry.theorem) {
        (Status::Proven, true) => [
            format!("Lean {lean} proves `{id}` of `{stem}.lean` from the axioms of its logic alone"),
            format!("lean {}", shell(&format!("{stem}.lean"))),
            format!("the line that follows `#print axioms {id}` names no axiom Lean does not have"),
            "the Rust is not to be used: transpile again, and the check stays".to_string(),
        ],
        (Status::Proven, false) => [
            format!("`ruchy prove` reports `{says}` as proven"),
            format!("ruchy prove {}", shell(file)),
            format!("{says}: proven"),
            "the program is not the one this contract was written for".to_string(),
        ],
        (Status::Checked, _) => [
            format!("`{says}` is checked where the Rust runs, and a failure ends the program with a fault"),
            format!("ruchy prove {}", shell(file)),
            format!("{says}: checked at run time"),
            "the program is not the one this contract was written for".to_string(),
        ],
    }
}

/// The contract of `module`. `found` is `oblige::all` of the module,
/// after `vc::mark` when Lean was used. `file` is the name of the
/// program and `stem` the name the three files share. Refused when
/// `found` is not the obligations of `module`.
pub fn file(
    module: &Module,
    found: &[Obligation],
    file: &str,
    stem: &str,
) -> Result<String, String> {
    let entries = entries(module, found)?;
    let about = format!(
        "The obligations of the ruchy program `{file}`: each place where it could fault, \
         and whether it is proven not to or is checked as the Rust runs."
    );
    let mut text = String::from("# Written by `ruchy transpile`.\n");
    let _ = write!(
        text,
        "metadata:\n  version: 1.0.0\n  kind: schema\n  description: {}\n  references:\n  - {}\n  - {}\n",
        quoted(&about),
        quoted(&format!("{stem}.rs")),
        quoted(&format!("{stem}.lean")),
    );
    text.push_str(if module.fns.is_empty() {
        "equations: {}\n"
    } else {
        "equations:\n"
    });
    for func in &module.fns {
        let _ = write!(
            text,
            "  {}:\n    formula: {}\n",
            quoted(&func.name),
            quoted(&header(func))
        );
    }
    text.push_str(if entries.is_empty() {
        "proof_obligations: []\n"
    } else {
        "proof_obligations:\n"
    });
    for entry in &entries {
        let says = says(entry.of);
        let property = says.split_once(' ').map_or(says.as_str(), |(_, rest)| rest);
        let status = match entry.of.status {
            Status::Proven => "proven",
            Status::Checked => "checked",
        };
        // No two entries state the same: the name comes first.
        let formal = match &entry.states {
            Some(states) => format!("{} : {states}", entry.id),
            None => says.clone(),
        };
        let _ = write!(
            text,
            "- id: {}\n  type: {}\n  property: {}\n  formal: {}\n  applies_to: {}\n  status: {status}\n",
            entry.id,
            word(entry.of.kind),
            quoted(property),
            quoted(&formal),
            quoted(&entry.of.func),
        );
        if entry.theorem {
            let _ = writeln!(text, "  lean_theorem: {}", entry.id);
        }
    }
    if !entries.is_empty() {
        text.push_str("falsification_tests:\n");
        for entry in &entries {
            let [prediction, harness, expected, fails] = test(entry, file, stem);
            let _ = write!(
                text,
                "- id: FALSIFY-{id}\n  name: {id}\n  prediction: {}\n  test_harness: {}\n  expected_output: {}\n  if_fails: {}\n",
                quoted(&prediction),
                quoted(&harness),
                quoted(&expected),
                quoted(&fails),
                id = entry.id,
            );
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(src: &str) -> Module {
        let program = crate::parse::parse(src).expect("parses");
        crate::lower::lower(&crate::check::check(&program).expect("checks"))
    }

    #[test]
    fn a_string_is_quoted_for_yaml() {
        assert_eq!(quoted("a `+` b"), "\"a `+` b\"");
        assert_eq!(quoted("x /\\ \"y\""), "\"x /\\\\ \\\"y\\\"\"");
        assert_eq!(quoted("a\nb\tc"), "\"a\\nb\\tc\"");
        assert_eq!(quoted("\u{7}\u{2028}é"), "\"\\u0007\\u2028é\"");
        assert_eq!(quoted("\u{fffe}\u{ffff}"), "\"\\uFFFE\\uFFFF\"");
    }

    #[test]
    fn an_id_is_the_name_of_the_theorem_when_there_is_one() {
        assert_eq!(id(2, 5, Some(3)), "ob_2_3");
        assert_eq!(id(2, 5, None), "ob_2_n5");
    }

    #[test]
    fn each_kind_has_a_word_of_pv() {
        assert_eq!(word(Kind::Index), "bound");
        assert_eq!(word(Kind::Rem), "bound");
        assert_eq!(word(Kind::Ends), "termination");
        assert_eq!(word(Kind::Requires), "precondition");
        assert_eq!(word(Kind::Prim), "precondition");
        assert_eq!(word(Kind::Ensures), "postcondition");
    }

    #[test]
    fn a_path_is_one_word_of_the_command() {
        assert_eq!(shell("dir/small-1.ruchy"), "dir/small-1.ruchy");
        assert_eq!(shell("my dir/a.ruchy"), "'my dir/a.ruchy'");
        assert_eq!(shell("it's $(x).ruchy"), "'it'\\''s $(x).ruchy'");
        let module = module(SMALL);
        let found = crate::oblige::all(&module, &[]);
        let text = file(&module, &found, "my dir/small.ruchy", "small").expect("a contract");
        assert!(text.contains("test_harness: \"ruchy prove 'my dir/small.ruchy'\"\n"));
        assert!(!text.contains("prove my dir"));
    }

    const SMALL: &str = "total def at (v : Vec Int 3) (i : Nat) : Int requires i < 3 := v[i]\n\
                         total def main : Int := at [1, 2, 3] 1 + 1\n";

    #[test]
    fn the_contract_of_a_small_program() {
        let module = module(SMALL);
        let found = crate::oblige::all(&module, &[]);
        let text = file(&module, &found, "dir/small.ruchy", "small").expect("a contract");
        let want = "# Written by `ruchy transpile`.\n\
metadata:\n  version: 1.0.0\n  kind: schema\n  \
description: \"The obligations of the ruchy program `dir/small.ruchy`: each place where it could fault, and whether it is proven not to or is checked as the Rust runs.\"\n  \
references:\n  - \"small.rs\"\n  - \"small.lean\"\n\
equations:\n  \"at\":\n    formula: \"at : Vec Int 3 -> Nat -> Int\"\n  \"main\":\n    formula: \"main : Int\"\n\
proof_obligations:\n\
- id: ob_0_n0\n  type: termination\n  property: \"the function ends\"\n  formal: \"at#0 the function ends\"\n  applies_to: \"at\"\n  status: proven\n\
- id: ob_0_n1\n  type: precondition\n  property: \"`requires` 1 holds at each call\"\n  formal: \"at#1 `requires` 1 holds at each call\"\n  applies_to: \"at\"\n  status: checked\n  lean_theorem: ob_0_n1\n\
- id: ob_0_0\n  type: bound\n  property: \"an index is inside its vector\"\n  formal: \"ob_0_0 : (((0 : Int) <= v0) /\\\\ (v0 < (3 : Int)))\"\n  applies_to: \"at\"\n  status: checked\n  lean_theorem: ob_0_0\n\
- id: ob_1_n0\n  type: termination\n  property: \"the function ends\"\n  formal: \"main#0 the function ends\"\n  applies_to: \"main\"\n  status: proven\n";
        assert!(text.starts_with(want), "{text}");
        let tests = text.split_once("falsification_tests:\n").expect("tests").1;
        assert!(
            tests.contains(
                "- id: FALSIFY-ob_0_n1\n  name: ob_0_n1\n  \
                 prediction: \"`at#1 `requires` 1 holds at each call` is checked where the Rust runs, and a failure ends the program with a fault\"\n  \
                 test_harness: \"ruchy prove dir/small.ruchy\"\n  \
                 expected_output: \"at#1 `requires` 1 holds at each call: checked at run time\"\n"
            ),
            "{tests}"
        );
        assert!(
            tests.contains(
                "- id: FALSIFY-ob_1_n0\n  name: ob_1_n0\n  \
                 prediction: \"`ruchy prove` reports `main#0 the function ends` as proven\"\n"
            ),
            "{tests}"
        );
    }

    #[test]
    fn a_proven_theorem_names_lean_as_what_can_show_it_false() {
        let module = module(SMALL);
        let mut found = crate::oblige::all(&module, &[]);
        assert_eq!(found[2].kind, Kind::Index);
        found[2].status = Status::Proven;
        let text = file(&module, &found, "small.ruchy", "small").expect("a contract");
        assert!(text.contains("  applies_to: \"at\"\n  status: proven\n  lean_theorem: ob_0_0\n"));
        // The Rust written from the same obligations cites that entry
        // and no other.
        let rust = crate::rust::emit_proven(&module, "small.ruchy", &found).expect("emits");
        let cited: Vec<&str> = rust
            .split("PROOF: ")
            .skip(1)
            .map(|rest| rest.split(" ").next().unwrap_or(""))
            .collect();
        assert_eq!(cited, ["ob_0_0"]);
        assert!(
            text.contains(&format!(
                "- id: FALSIFY-ob_0_0\n  name: ob_0_0\n  \
                 prediction: \"Lean {} proves `ob_0_0` of `small.lean` from the axioms of its logic alone\"\n  \
                 test_harness: \"lean small.lean\"\n",
                crate::vc::LEAN_VERSION
            )),
            "{text}"
        );
    }

    /// One entry for each obligation, in order, each id once; and the
    /// theorems named are those of the Lean file, no more and no fewer.
    #[test]
    fn the_contract_lists_what_prove_and_the_lean_file_list() {
        let module = module(SMALL);
        let found = crate::oblige::all(&module, &[]);
        let text = file(&module, &found, "small.ruchy", "small").expect("a contract");
        let ids: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("- id: ob_"))
            .collect();
        assert_eq!(ids.len(), found.len());
        let once: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(once.len(), ids.len());
        let lean = crate::vc::file(&module, &found);
        let stated: Vec<&str> = lean
            .lines()
            .filter_map(|line| line.strip_prefix("theorem "))
            .map(|rest| rest.split([' ', '(']).next().unwrap_or(""))
            .collect();
        let named: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("  lean_theorem: "))
            .collect();
        assert!(!stated.is_empty());
        assert_eq!(named, stated);
    }

    #[test]
    fn obligations_of_another_module_are_refused() {
        let small = module(SMALL);
        let found = crate::oblige::all(&small, &[]);
        // Fewer obligations than theorems.
        let few = file(&small, &[], "small.ruchy", "small");
        assert_eq!(
            few,
            Err("`at` has 1 theorems and 0 obligations".to_string())
        );
        // An obligation of a function the module does not have.
        let other = module("def main : f64 := 1.5\n");
        let none = file(&other, &found, "one.ruchy", "one");
        assert_eq!(
            none,
            Err("an obligation of `at` is of no function".to_string())
        );
    }

    #[test]
    fn a_program_with_no_obligation_has_empty_lists() {
        let module = module("def main : f64 := 1.5\n");
        let text = file(&module, &[], "one.ruchy", "one").expect("a contract");
        assert!(text.contains("proof_obligations: []\n"), "{text}");
        assert!(!text.contains("falsification_tests:"), "{text}");
    }
}
