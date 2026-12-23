//! A vector that nothing reads again is given to a function without a copy
//! (`src/rust/last.rs`), and the program still gives what the interpreter
//! gives.

#[path = "common/emitted.rs"]
mod emitted;
use emitted::both;

/// The text of the function `name`.
fn body<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text.find(&format!("\n// {name}\n")).expect(name);
    let rest = &text[at + 1..];
    &rest[..rest.find("\n}\n").expect("an end")]
}

/// How many arguments are copies in the calls that a function makes.
fn copies(text: &str) -> Vec<usize> {
    let calls = text.lines().filter(|l| l.contains("(rt, "));
    calls.map(|l| l.matches(".clone()").count()).collect()
}

#[test]
fn the_last_read_of_a_vector_gives_it_away() {
    let (text, _) = both("last", include_str!("last/data.ruchy"), true);
    // `b := sweep a b` copies the reference to `a`, which is read later
    assert_eq!(copies(body(&text, "turns")), [1, 1, 0]);
    assert_eq!(copies(body(&text, "kept")), [1, 2, 2, 1]);
    assert_eq!(copies(body(&text, "either")), [1, 0, 0]);
    // what a function returns, and what it was given to write into
    assert!(!body(&text, "sweep").contains("r1.clone()"), "{text}");
    assert!(!body(&text, "pick").contains(".clone()"), "{text}");
    // `v` is read again in the loop of the sum
    assert!(body(&text, "late").contains("r0.clone();"), "{text}");
    // the contract of `bump` reads `o` once more
    assert!(body(&text, "bump").contains("r0.clone()"), "{text}");
}
