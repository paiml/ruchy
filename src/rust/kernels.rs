//! The aprender built-ins as Rust text, for the programs that `ruchy
//! transpile` writes.
//!
//! The interpreter calls the `aprender-*` crates. A transpiled program uses
//! no crate, so `kernels/*.rs` has the same algorithms once more: each does
//! the operations of the crate in the crate's order, and refuses what the
//! interpreter refuses. `kernels/tests.rs` compares the two bit by bit.

use crate::ir::{Module, Op};
use crate::prelude::APRENDER;
use std::collections::HashSet;

/// The kernels. Each function stands alone, with a blank line after it and
/// none in it.
pub(super) const TEXTS: [&str; 6] = [
    include_str!("kernels/common.rs"),
    include_str!("kernels/solve.rs"),
    include_str!("kernels/fft.rs"),
    include_str!("kernels/rand.rs"),
    include_str!("kernels/sparse.rs"),
    include_str!("kernels/tensor.rs"),
];

/// What `item` defines, as code that uses it has it: a function with its
/// bracket, a type by its name alone.
fn mark(item: &str) -> Option<String> {
    item.lines().find_map(|line| {
        let (word, rest) = line.split_once(' ')?;
        let name = rest.split(|c| !letter(c)).next()?;
        match word {
            "fn" => Some(format!("{name}(")),
            "type" => Some(name.to_string()),
            _ => None,
        }
    })
}

/// Whether `c` can be part of a name.
fn letter(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The marks in the code of `text`: each name, and each with the bracket that
/// follows it.
fn marks<'a>(text: &'a str, found: &mut HashSet<&'a str>) {
    let lines = text.lines();
    for line in lines.filter(|line| !line.trim_start().starts_with("//")) {
        let mut from = 0;
        while let Some(at) = line[from..].find(letter) {
            let start = from + at;
            let len = line[start..].find(|c| !letter(c));
            let end = len.map_or(line.len(), |len| start + len);
            found.insert(&line[start..end]);
            if line[end..].starts_with('(') {
                found.insert(&line[start..=end]);
            }
            from = end;
        }
    }
}

/// Whether `ops` use a built-in that calls aprender. No other needs a kernel.
fn calls_aprender(ops: &[Op]) -> bool {
    let kernel = |name: &str| APRENDER.iter().any(|entry| entry.name == name);
    ops.iter().any(|op| match op {
        Op::Prim(_, name, _) | Op::PrimRef(_, name) => kernel(name),
        _ => super::inner(op).into_iter().any(calls_aprender),
    })
}

/// The kernels of the program `module`, written as `body`.
pub(super) fn of(module: &Module, body: &str) -> String {
    let calls = |f| super::recursion::runs(f).any(calls_aprender);
    if module.fns.iter().any(calls) {
        return needed(body);
    }
    debug_assert_eq!(needed(body), "", "a kernel for a built-in without aprender");
    String::new()
}

/// The kernels that `body` calls, and those they use themselves.
pub(super) fn needed(body: &str) -> String {
    let mut rest: Vec<(String, &str)> = TEXTS
        .iter()
        .flat_map(|text| text.split("\n\n"))
        .filter_map(|item| Some((mark(item)?, item.trim_end())))
        .collect();
    let mut used = HashSet::new();
    marks(body, &mut used);
    // A type in `body` is a word in a string of the program.
    used.retain(|mark| mark.ends_with('('));
    let mut out = String::new();
    while !used.is_empty() {
        let (found, others): (Vec<_>, Vec<_>) =
            (rest.into_iter()).partition(|(mark, _)| used.contains(mark.as_str()));
        rest = others;
        used.clear();
        for (_, item) in found {
            marks(item, &mut used);
            out.push('\n');
            out.push_str(item);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests;
