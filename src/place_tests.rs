//! Loops that share vectors (`src/place.rs`, `lean/Ruchy/Place.lean`).

use super::{accepted, apply, fuse, module, step, Step};

/// The turns of two loops over `i`, which share `y`, and may be one loop.
const GOOD: [(&str, &str); 8] = [
    ("y[i] := x[i] * 2.0", "y[i] := y[i] + 1.0"),
    ("y[i] := y[i] + x[i]", "s := s * 0.5 + y[i]"),
    // a row of a table
    (
        "y[r * 3 + i] := x[i]",
        "y[r * 3 + i] := y[r * 3 + i] * x[i + 1]",
    ),
    ("y[i + r - 1] := x[i]", "y[i + r - 1] := 1.0 - y[i + r - 1]"),
    // the place has another name
    (
        "y[i] := x[i]",
        "let h := i\n    let t := y[h]\n    y[h] := t * t",
    ),
    // in a branch, and in a loop
    (
        "y[i] := x[i] - 0.5",
        "if y[i] > 0.0 then\n      y[i] := y[i] * 3.0",
    ),
    (
        "y[i] := 0.0",
        "for j in 0..4 do\n      y[i] := y[i] * 0.5 + x[j]",
    ),
    // the length does not change
    ("y[i] := x[i]", "y[i] := y[i] + nat_to_f64 y.len"),
];

/// Those that may not, as a turn needs what a later or an earlier one makes.
const BAD: [(&str, &str); 9] = [
    ("y[i] := x[i]", "s := s * 0.5 + y[i + 1]"),
    ("y[i + 1] := x[i]", "s := s * 0.5 + y[i]"),
    ("y[i] := x[i]", "s := s * 0.5 + y[0]"),
    ("y[i] := x[i]", "s := s * 0.5 + sum y"),
    ("y[3 - i] := x[i]", "y[3 - i] := y[3 - i] + 1.0"),
    ("y[p[i]] := x[i]", "y[p[i]] := y[p[i]] + 1.0"),
    (
        "y[q + i] := x[i]\n    q := 1 - q",
        "y[q + i] := y[q + i] + 1.0",
    ),
    ("y[i] := x[i]", "y := x"),
    ("s := s + x[i]", "y[i] := y[i] + s"),
];

/// A function for each of `turns`, and a program that uses all.
fn program(turns: &[(&str, &str)]) -> String {
    let mut out = String::new();
    let mut main = "def main : f64 :=
  let ⟨n, z⟩ := zeros 12
  let mut x := z
  for i in 0..12 do
    x[i] := nat_to_f64 (i * 7 % 11) * 0.25 - 1.0
  let ⟨m, o⟩ := fill 4 1
  let mut p := o
  p[0] := 0
  p[3] := 0
  let mut all := 0.0
"
    .to_string();
    for (k, (one, two)) in turns.iter().enumerate() {
        out += &format!(
            "\
def f{k} (x : Vec f64 n) (p : Vec Nat m) (r : Nat) : f64
  requires r > 0 && r < 100 :=
  let mut y := x
  let mut s := 1.0
  let mut q := 0
  for i in 0..4 do
    {one}
  for i in 0..4 do
    {two}
  s + sum y + nat_to_f64 q
"
        );
        main += &format!("  all := all * 0.75 + f{k} x p 2\n");
    }
    out + &main + "  all\n"
}

fn steps(turns: &[(&str, &str)]) -> Vec<Step> {
    let name = |k: usize| format!("f{k}");
    (0..turns.len()).map(|k| fuse(&name(k), 0, 1)).collect()
}

#[test]
fn loops_that_share_a_vector_are_one_if_each_turn_has_its_own_place() {
    let plain = module(&program(&GOOD));
    let (fast, _) = apply(&plain, &steps(&GOOD)).expect("a version");
    fast.verify().expect("a program");
    let run = |m| crate::vm::run(m).expect("a value");
    assert_eq!(run(&fast), run(&plain));
    let plain = module(&program(&BAD));
    crate::vm::run(&plain).expect("a value");
    for (step, turns) in steps(&BAD).into_iter().zip(BAD) {
        let why = apply(&plain, std::slice::from_ref(&step));
        let wanted = format!("{step}: one of the two uses what the other wrote");
        assert_eq!(why.map(|_| ()), Err(wanted), "{turns:?}");
    }
}

/// The first loop writes a number the second one, or itself, runs up to.
#[test]
fn a_bound_that_a_turn_writes_keeps_loops_apart() {
    let src = "\
def g (x : Vec f64 n) (m : Nat) : f64 requires m <= x.len && m <= 4 :=
  let mut t := 0.0
  for i in 0..m do
    t := t * 0.5 + x[i]
  t
def f (x : Vec f64 n) : f64 requires x.len >= 4 :=
  let mut m := 4
  for i in 0..m do
    m := 2
  g x m
def main : f64 :=
  let ⟨n, z⟩ := zeros 4
  let mut x := z
  for i in 0..4 do
    x[i] := nat_to_f64 i + 1.0
  f x
";
    let both = [super::inline("f", "g"), fuse("f", 0, 1)];
    let why = apply(&module(src), &both).map(|_| ());
    let wanted = "fuse f 0 1: one of the two uses what the other wrote";
    assert_eq!(why, Err(wanted.to_string()));
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn lean_accepts_loops_that_share_a_vector() {
    let plain = module(&program(&GOOD));
    let (fast, done) = apply(&plain, &steps(&GOOD)).expect("a version");
    assert!(accepted(&plain, &fast, &done));
}

/// Rows added to a vector, and to rows of a table, several at a time.
const ROWS: &str = "\
def fold_rows (a : Vec f64 k) (u : Vec f64 m) (o : Vec f64 n) : Vec f64 n
  requires u.len * o.len <= a.len :=
  let mut y := o
  for i in 0..u.len do
    for j in 0..o.len do
      y[j] := y[j] * 0.5 + max_f64 a[i * o.len + j] u[i]
  y
def product (a : Vec f64 k) (b : Vec f64 k) (n : Nat) (o : Vec f64 k) : Vec f64 k
  requires n * n <= a.len && n < 100 :=
  let mut y := o
  for i in 0..n do
    for g in 0..n do
      let v := a[i * n + g]
      for j in 0..n do
        y[i * n + j] := y[i * n + j] + v * b[g * n + j]
  y
def main : f64 :=
  let ⟨k, z⟩ := zeros 49
  let mut a := z
  for i in 0..49 do
    a[i] := nat_to_f64 (i % 13) * 0.7 - 3.0
  let ⟨m, u⟩ := fill 7 0.5
  let c := product a a 7 z
  let y := fold_rows a u u
  c[0] + 2.0 * c[13] - c[48] + y[0] * 3.0 + y[6]
";

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn turns_that_add_to_the_same_vector_are_done_at_once() {
    let plain = module(ROWS);
    let steps = [step("fold_rows", 0, 4), step("product", 1, 2)];
    let (fast, done) = apply(&plain, &steps).expect("a version");
    fast.verify().expect("a program");
    let run = |m| crate::vm::run(m).expect("a value");
    assert_eq!(run(&fast), run(&plain));
    assert!(accepted(&plain, &fast, &done));
}
