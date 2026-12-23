//! Faster versions of a function that Lean has proven to give the same.
//!
//! A recipe is a list of rewrites, one per line of its text:
//!
//! ```text
//! -- the body of `dot` in place of the first call of it in `rows`
//! inline rows dot
//! -- eight turns at once of the first loop of `rows`
//! jam rows 0 8
//! -- the first and the third loop of `stats` as one
//! fuse stats 0 2
//! ```
//!
//! Each is a definition of `lean/Ruchy/Recipe.lean` with a proof that it
//! changes no result. `src/rewrite.rs` does the same to the IR, and nobody
//! has to trust that it does: [`proof`] has Lean work the recipe out itself
//! and compare what it gets with the function that is compiled. Lean's
//! programs have no types, so those of the registers are not compared:
//! `Module::verify_types` checks them, but not the lengths in them.

use crate::ir::Module;
use crate::lean_ir;
use crate::rewrite::Done;
use std::fmt::Write;

/// One line of a recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub func: String,
    pub what: What,
}

/// What is done to a function. A loop goes by its number among the `for`s
/// of the function, in the order they start.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// So many turns of a loop at once.
    Jam(usize, u32),
    /// Two loops as one.
    Fuse(usize, usize),
    /// The body of a function in place of the first call of it.
    Inline(String),
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let func = &self.func;
        match &self.what {
            What::Jam(which, turns) => write!(f, "jam {func} {which} {turns}"),
            What::Fuse(which, other) => write!(f, "fuse {func} {which} {other}"),
            What::Inline(called) => write!(f, "inline {func} {called}"),
        }
    }
}

/// The steps as `parse` reads them.
pub fn text(steps: &[Step]) -> String {
    steps.iter().map(|s| format!("{s}\n")).collect()
}

/// The most turns one step does at once.
pub const MOST_TURNS: u32 = 64;

/// The steps of a recipe's text.
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut steps = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split("--").next().unwrap_or("");
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        steps.push(step(&words).ok_or_else(|| {
            format!(
                "line {}: a step is `jam <function> <loop> <turns>` with 2 to {MOST_TURNS} turns, \
                 `fuse <function> <loop> <loop>` or `inline <function> <called function>`",
                n + 1
            )
        })?);
    }
    Ok(steps)
}

fn step(words: &[&str]) -> Option<Step> {
    let (func, what) = match words {
        ["jam", func, which, turns] => {
            let turns = turns.parse().ok().filter(|n| (2..=MOST_TURNS).contains(n));
            (func, What::Jam(which.parse().ok()?, turns?))
        }
        ["fuse", func, which, other] => {
            (func, What::Fuse(which.parse().ok()?, other.parse().ok()?))
        }
        ["inline", func, called] => (func, What::Inline(called.to_string())),
        _ => return None,
    };
    let func = func.to_string();
    Some(Step { func, what })
}

/// The module with the recipe applied, and how each step was done.
pub fn apply(module: &Module, steps: &[Step]) -> Result<(Module, Vec<Done>), String> {
    let mut module = module.clone();
    let mut done = Vec::new();
    for step in steps {
        let how = crate::rewrite::apply(&mut module, step);
        done.push(how.map_err(|e| format!("{step}: {e}"))?);
    }
    Ok((module, done))
}

/// The Lean file whose theorem `same` says that `fast`, which the steps
/// `done` made of `plain`, gives what `plain` gives, for `root` and all it
/// calls.
pub fn proof(plain: &Module, fast: &Module, done: &[Done], root: &str) -> Result<String, String> {
    // A long program is a deep term.
    let mut out = String::from("import Ruchy.Recipe\nopen Ruchy\nset_option maxRecDepth 100000\n");
    let mut names = vec![root.to_string()];
    // A function that `fast` calls no longer is in both all the same.
    for (name, module) in [("plain", plain), ("fast", fast)] {
        let program = lean_ir::program(module, &mut names)?;
        let _ = write!(out, "\ndef {name} : Prog := {program}\n");
    }
    let steps: Vec<String> = done.iter().map(Done::lean).collect();
    let _ = write!(out, "\ndef recipe : Recipe := [{}]\n", steps.join(",\n  "));
    out += "\ntheorem same : plain.Eqv fast :=\n  Recipe.makes_eqv (r := recipe) (by decide +kernel)\n";
    out += "\n#print axioms same\n";
    Ok(out)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "recipe_tests.rs"]
mod tests;
