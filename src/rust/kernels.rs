//! The aprender built-ins as Rust text, for the programs that `ruchy
//! transpile` writes.
//!
//! The interpreter calls the `aprender-*` crates. A transpiled program uses
//! no crate, so `kernels/*.rs` has the same algorithms once more: each does
//! the operations of the crate in the crate's order, and refuses what the
//! interpreter refuses. `kernels/tests.rs` compares the two bit by bit.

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

/// Whether the code in `text` has `mark`, and not as part of a longer name.
fn has(text: &str, mark: &str) -> bool {
    let whole = |line: &str, at: usize| {
        let after = &line[at + mark.len()..];
        !line[..at].ends_with(letter) && (mark.ends_with('(') || !after.starts_with(letter))
    };
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .any(|line| line.match_indices(mark).any(|(at, _)| whole(line, at)))
}

/// The kernels that `body` calls, and those they use themselves.
pub(super) fn needed(body: &str) -> String {
    let mut rest: Vec<(String, &str)> = TEXTS
        .iter()
        .flat_map(|text| text.split("\n\n"))
        .filter_map(|item| Some((mark(item)?, item.trim_end())))
        .collect();
    let (mut out, mut from) = (String::new(), body.to_string());
    while !from.is_empty() {
        // A type in `body` is a word in a string of the program.
        let (found, others): (Vec<_>, Vec<_>) = rest
            .into_iter()
            .partition(|(mark, _)| has(&from, mark) && (!out.is_empty() || mark.ends_with('(')));
        rest = others;
        from.clear();
        for (_, item) in found {
            from.push('\n');
            from.push_str(item);
            from.push('\n');
        }
        out.push_str(&from);
    }
    out
}

#[cfg(test)]
mod tests;
