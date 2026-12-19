//! What the soundness argument says of memory (M2, M3 of
//! `docs/specifications/ruchy-5.0-diet-soundness.md`), as programs: a
//! write into a vector is not seen through another name, a function
//! holds the values it captured when it was made, and it cannot name
//! itself.

use ruchy::cli::{run, OK, REJECTED};
use std::path::PathBuf;

/// The status, and what `ruchy run` printed and reported.
fn runs(name: &str, src: &str) -> (u8, String, String) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sharing-{name}.ruchy"));
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    let args = ["run".to_string(), path.to_string_lossy().into_owned()];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(&args, &mut out, &mut err);
    let text = |b| String::from_utf8(b).expect("text");
    (status, text(out), text(err))
}

fn gives(name: &str, src: &str) -> String {
    let (status, out, err) = runs(name, src);
    assert_eq!((status, err.as_str()), (OK, ""), "{src}");
    out.trim_end().to_string()
}

#[test]
fn a_write_into_a_vector_is_not_seen_through_another_name() {
    // Two names: the write copies.
    let two = "def main : (Int, Int) :=\n  let mut xs := [1, 2]\n  let ys := xs\n  \
               xs[0] := 9\n  (xs[0], ys[0])\n";
    assert_eq!(gives("two", two), "(9, 1)");
    // A function holds the vector.
    let held = "def main : (Int, Int) :=\n  let mut xs := [1, 2]\n  let g := fun i => xs[i]\n  \
                xs[0] := 9\n  (xs[0], g 0)\n";
    assert_eq!(gives("held", held), "(9, 1)");
    // A vector inside a vector.
    let inside = "def main : (Int, Int) :=\n  let row := [1, 2]\n  let mut m := [row, row]\n  \
                  let mut r := m[0]\n  r[0] := 9\n  m[0] := r\n  (m[0][0], m[1][0])\n";
    assert_eq!(gives("inside", inside), "(9, 1)");
}

#[test]
fn a_function_holds_the_values_it_captured_when_it_was_made() {
    let later = "def main : Int :=\n  let mut x := 1\n  let g := fun y => x + y\n  \
                 x := 10\n  g 1\n";
    assert_eq!(gives("later", later), "2");
    // The new function holds the old one, not itself.
    let over = "def main : Int :=\n  let mut g := fun y => y\n  g := fun y => g y + 1\n  g 1\n";
    assert_eq!(gives("over", over), "2");
}

#[test]
fn a_function_cannot_name_itself() {
    let own = "def main : Int :=\n  let g := fun y => g y\n  g 1\n";
    let (status, out, err) = runs("own", own);
    assert_eq!((status, out.as_str()), (REJECTED, ""), "{err}");
    assert!(err.contains("unknown name `g`"), "{err}");
}
