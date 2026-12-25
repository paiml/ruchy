//! A loop the emitter runs over windows of its vectors gives what the
//! interpreter gives: the same value where every window fits, and the same
//! fault, after the same output, where one does not.

use std::path::Path;
use std::process::Command;

/// The exit status and output of `src` interpreted and built, and whether
/// the emitted Rust has a window.
fn both(name: &str, src: &str) -> (Option<i32>, String) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("windows-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("t.ruchy");
    std::fs::write(&file, src).unwrap();
    let ruchy = |args: &[&str]| {
        let mut run = Command::new(env!("CARGO_BIN_EXE_ruchy"));
        run.args(args)
            .arg(&file)
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    let text = String::from_utf8(ruchy(&["transpile"]).stdout).unwrap();
    let has = text.contains("Some(w0)") || text.contains("Some(v0)");
    assert!(has, "{name} has no window:\n{text}");
    std::fs::write(dir.join("t.rs"), &text).unwrap();
    let built = Command::new("rustc")
        .args(["--edition", "2021", "-O", "-o", "t", "t.rs"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let native = Command::new(dir.join("t")).output().unwrap();
    let spec = ruchy(&["run", "--engine", "vm"]);
    assert_eq!(native.status.code(), spec.status.code(), "{name}");
    assert_eq!(native.stdout, spec.stdout, "{name}");
    (spec.status.code(), String::from_utf8(spec.stdout).unwrap())
}

/// Adds `rows` rows of `d` elements of a vector of `len` into another
/// one, whose windows are read and written. With `print`, every turn
/// prints a dot first, so the output tells at which turn a fault was.
fn rows(name: &str, print: bool, [len, rows, d]: [u64; 3]) -> (Option<i32>, String) {
    let (dot, gives, ok) = if print {
        ("nat_to_f64 (print \".\")?", "Result f64 IoError", "Ok s")
    } else {
        ("0.0", "f64", "s")
    };
    both(
        name,
        &format!(
            "def f (x : Vec f64 n) (rows : Nat) (d : Nat) : {gives} :=\n  \
             let mut a := zeros 8\n  let mut s := 0.0\n  \
             for r in 0..rows do\n    for j in 0..d do\n      \
             s := s + {dot}\n      \
             a[j] := a[j] + x[r * d + j]\n      s := s + a[j]\n  {ok}\n\n\
             def main : {gives} :=\n  let mut x := zeros {len}\n  \
             for i in 0..{len} do\n    x[i] := nat_to_f64 i\n  \
             let ⟨n, y⟩ := x\n  f y {rows} {d}\n"
        ),
    )
}

#[test]
fn a_loop_whose_windows_fit_gives_the_same_value() {
    for print in [false, true] {
        let (code, out) = rows(&format!("fit-{print}"), print, [12, 3, 4]);
        assert_eq!(code, Some(0), "{out}");
        assert_eq!(out.matches('.').count() > 12, print, "{out}");
    }
}

#[test]
fn an_empty_loop_at_the_end_of_a_vector_does_not_fault() {
    let (code, out) = rows("empty", false, [1, 3, 0]);
    assert_eq!(code, Some(0), "{out}");
}

#[test]
fn a_loop_past_the_end_faults_at_the_same_turn() {
    // The third row has two of its four elements: it faults at turn 11.
    let (code, out) = rows("past", true, [10, 3, 4]);
    assert_ne!(code, Some(0), "{out}");
    assert_eq!(out.matches('.').count(), 11, "{out}");
    // The vector that is written has 8 elements: turn 9 is past it.
    let (code, out) = rows("past-written", true, [20, 1, 9]);
    assert_ne!(code, Some(0), "{out}");
    assert_eq!(out.matches('.').count(), 9, "{out}");
}

#[test]
fn a_place_that_overflows_faults_as_the_interpreter_does() {
    let (code, out) = both(
        "overflow",
        "def f (x : Vec f64 n) (r : Nat) (d : Nat) : f64 :=\n  let mut s := 0.0\n  \
         for j in 0..2 do\n    s := s + x[r * d + j]\n  s\n\n\
         def main : f64 := f [1.0, 2.0] 1099511627776 1099511627776\n",
    );
    assert_ne!(code, Some(0), "{out}");
}

/// The variable added before the last part of the place: each step on the
/// way is without an overflow check, and none may differ.
#[test]
fn the_variable_can_come_before_other_parts_of_the_place() {
    let program = |q: u64| {
        format!(
            "def f (x : Vec f64 n) (r : Nat) (q : Nat) (d : Nat) : f64 :=\n  let mut s := 0.0\n  for j in 0..d do\n    s := s + x[r + j + q] * x[j + q + r]\n  s\n\ndef main : f64 :=\n  let mut v := zeros 12\n  for i in 0..12 do\n    v[i] := nat_to_f64 i\n  let ⟨n, x⟩ := v\n  f x 3 {q} 4\n"
        )
    };
    // 25 + 36 + 49 + 64, at places 5 to 8.
    assert_eq!(both("order", &program(2)), (Some(0), "174.0\n".to_string()));
    let past = both("order-past", &program(6));
    assert_eq!(past, (Some(3), String::new()));
}

/// The bound of a loop is read once, before its first turn: a body that
/// writes the variable the bound came from changes neither the turns nor
/// the size of the window.
#[test]
fn a_body_that_writes_the_bound_does_not_move_the_window() {
    let program = |len: u64| {
        format!(
            "def f (x : Vec f64 n) (k : Nat) (d : Nat) : f64 :=\n  let mut s := 0.0\n  let mut m := k\n  \
             for r in 0..3 do\n    for j in 0..m do\n      s := s + x[r * d + j]\n      \
             m := m + 1\n    m := k\n  s + nat_to_f64 m\n\n\
             def main : f64 :=\n  let mut v := zeros {len}\n  \
             for i in 0..{len} do\n    v[i] := nat_to_f64 i\n  let ⟨n, x⟩ := v\n  f x 4 4\n"
        )
    };
    // The sum of 0 to 11, and `k`.
    assert_eq!(both("bound", &program(12)), (Some(0), "70.0\n".to_string()));
    assert_eq!(both("bound-past", &program(11)), (Some(3), String::new()));
}

/// Places before the loop's variable: windows start at its first value.
#[test]
fn a_place_before_the_variable_gives_what_the_interpreter_gives() {
    let program = |lo: u64, hi: u64, d: u64| {
        format!(
            "def f (x : Vec f64 n) (lo : Nat) (hi : Nat) (d : Nat) : Result f64 IoError :=\n  let mut s := 0.0\n  \
             for i in lo..hi do\n    s := s + nat_to_f64 (print \".\")?\n    \
             s := s + x[i - d] * x[i] + x[i + 1]\n  Ok s\n\n\
             def main : Result f64 IoError :=\n  let mut v := zeros 8\n  \
             for i in 0..8 do\n    v[i] := nat_to_f64 i\n  let ⟨n, x⟩ := v\n  f x {lo} {hi} {d}\n"
        )
    };
    for (name, lo, hi, d, code, dots) in [
        ("near", 2, 7, 2, 0, 5),
        // Nothing to run, and no fault: not even for a difference below 0.
        ("near-empty", 3, 3, 1, 0, 0),
        ("near-backwards", 5, 2, 9, 0, 0),
        // `x[8]` at the sixth turn, and `1 - 2` at the first.
        ("near-past", 2, 8, 2, 3, 6),
        ("near-below", 1, 4, 2, 3, 1),
    ] {
        let (got, out) = both(name, &program(lo, hi, d));
        assert_eq!(got, Some(code), "{name}: {out}");
        let turns = out.lines().filter(|l| *l == ".").count();
        assert_eq!(turns, dots, "{name}: {out}");
    }
}

/// Rows that a loop around takes at once from the vector it splits.
#[test]
fn rows_taken_at_once_give_what_the_interpreter_gives() {
    let program = |[len, lo, hi, d]: [u64; 4]| {
        format!(
            "def f (x : Vec f64 n) (lo : Nat) (hi : Nat) (d : Nat) : Result f64 IoError :=\n  let mut s := 0.0\n  \
             for r in lo..hi do\n    let mut p := 0.0\n    \
             for j in 0..d do\n      p := p + nat_to_f64 (j + 1) * x[r * d + j]\n    \
             s := s * 2.0 + p + nat_to_f64 (print \".\")?\n  Ok s\n\n\
             def main : Result f64 IoError :=\n  let mut v := zeros {len}\n  \
             for i in 0..{len} do\n    v[i] := nat_to_f64 i\n  let ⟨n, x⟩ := v\n  f x {lo} {hi} {d}\n"
        )
    };
    for (name, sizes, code, dots) in [
        ("split", [12, 0, 3, 4], 0, 3),
        ("split-from", [12, 1, 3, 4], 0, 2),
        ("split-longer", [15, 0, 3, 4], 0, 3),
        // No turns, or turns of no elements, also where no row could be.
        ("split-none", [2, 9, 9, 4], 0, 0),
        ("split-backwards", [2, 9, 1, 4], 0, 0),
        ("split-empty", [2, 0, 3, 0], 0, 3),
        // The third row is cut short, or there is none.
        ("split-past", [11, 0, 3, 4], 3, 2),
        ("split-far", [12, 0, 1 << 40, 4], 3, 3),
        // `r * d` overflows for the last turn, which is never reached,
        // or for the first.
        ("split-last", [12, 0, u64::MAX, 4], 3, 3),
        ("split-first", [12, 1 << 62, (1 << 62) + 1, 4], 3, 0),
    ] {
        let (got, out) = both(name, &program(sizes));
        assert_eq!(got, Some(code), "{name}: {out}");
        let turns = out.lines().filter(|l| *l == ".").count();
        assert_eq!(turns, dots, "{name}: {out}");
    }
}
