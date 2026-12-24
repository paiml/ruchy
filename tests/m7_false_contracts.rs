//! M7 False-Contract Refusal Suite (>= 25 distinct unsound contracts).
//! Every case below contains an unprovable or false obligation/contract and
//! MUST be rejected by `ruchy prove --strict`. Without `RUCHY_LEAN` nothing is
//! proven at all, so the test says something of the prover only where Lean is:
//! `with_lean_as_well` asks for it.

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

const FALSE_CASES: &[(&str, &str)] = &[
    ("01_oob_upper_index", "def f (xs : Vec Int 4) : Int := xs[4]\ndef main : Int := f [1, 2, 3, 4]\n"),
    ("02_index_from_the_end", "def f (xs : Vec Int n) : Int := xs[xs.len - 1]\ndef main : Int := f [1, 2, 3, 4]\n"),
    ("03_oob_loop_plus_one", "def f (xs : Vec Int 4) : Int :=\n  let mut s : Int := 0\n  for i in 0..5 do\n    s := s + xs[i]\n  s\ndef main : Int := f [1, 2, 3, 4]\n"),
    ("04_div_by_zero_const", "def f (x : Int) : Int := x / 0\ndef main : Int := f 1\n"),
    ("05_rem_by_zero_const", "def f (x : Int) : Int := x % 0\ndef main : Int := f 1\n"),
    ("06_div_by_unconstrained_var", "def f (x : Int) (y : Int) : Int := x / y\ndef main : Int := f 10 2\n"),
    ("07_rem_by_unconstrained_var", "def f (x : Int) (y : Int) : Int := x % y\ndef main : Int := f 10 2\n"),
    ("08_div_int_min_neg_one", "def f (x : Int) (y : Int) : Int\n  requires y != 0 := x / y\ndef main : Int := f 10 2\n"),
    ("09_add_overflow_unbounded", "def f (x : Int) (y : Int) : Int := x + y\ndef main : Int := f 1 2\n"),
    ("10_sub_overflow_unbounded", "def f (x : Int) (y : Int) : Int := x - y\ndef main : Int := f 1 2\n"),
    ("11_mul_overflow_unbounded", "def f (x : Int) (y : Int) : Int := x * y\ndef main : Int := f 2 3\n"),
    ("12_neg_int_min_overflow", "def f (x : Int) : Int := -x\ndef main : Int := f 1\n"),
    ("13_nat_underflow_const", "def f : Nat :=\n  let a : Nat := 0\n  let b : Nat := 1\n  a - b\ndef main : Nat := f\n"),
    ("14_nat_underflow_unbounded", "def f (a : Nat) (b : Nat) : Nat := a - b\ndef main : Nat := f 5 3\n"),
    ("15_nat_add_overflow", "def f (a : Nat) (b : Nat) : Nat := a + b\ndef main : Nat := f 1 2\n"),
    ("16_nat_mul_overflow", "def f (a : Nat) (b : Nat) : Nat := a * b\ndef main : Nat := f 2 3\n"),
    ("17_forged_fin_at_len", "def f (xs : Vec Int 4) : Fin 4 := fin xs 4\ndef main : Int := 0\n"),
    ("18_forged_fin_unbounded", "def f (xs : Vec Int 4) (i : Nat) : Fin 4 := fin xs i\ndef main : Int := 0\n"),
    ("19_false_ensures_nonneg", "def f (x : Int) : Int\n  ensures result >= 0 := x\ndef main : Int := f 1\n"),
    ("20_false_ensures_strictly_greater", "def f (x : Int) : Int\n  requires x >= 0\n  requires x <= 100\n  ensures result > x + 1 := x + 1\ndef main : Int := f 5\n"),
    ("21_weak_requires_for_index", "def f (xs : Vec Int 4) (i : Nat) : Int\n  requires i >= 0\n  requires i <= 4 := xs[i]\ndef main : Int := f [1, 2, 3, 4] 0\n"),
    ("22_index_one_below", "def f (xs : Vec Int 4) (i : Nat) : Int\n  requires i < 4 := xs[i - 1]\ndef main : Int := f [1, 2, 3, 4] 0\n"),
    ("23_str_oob_index", "def f (s : Str) (i : Nat) : Nat := s[i]\ndef main : Nat := f \"hi\" 0\n"),
    ("24_str_index_at_len", "def f (s : Str) : Nat := s[s.len]\ndef main : Nat := 0\n"),
    ("25_double_add_overflow", "def f (x : Int) : Int\n  requires x >= 0 := x + x + 1\ndef main : Int := f 1\n"),
    ("26_shifted_index_oob", "def f (xs : Vec Int 4) (i : Nat) : Int\n  requires i >= 0\n  requires i < 4 := xs[i + 1]\ndef main : Int := f [1, 2, 3, 4] 0\n"),
];

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn with_lean_as_well() {
    assert!(std::env::var_os("RUCHY_LEAN").is_some());
    reject_all("with-lean");
}

#[test]
fn rejects_all_26_false_contracts_under_strict_prove() {
    reject_all("without");
}

fn reject_all(of: &str) {
    assert!(FALSE_CASES.len() >= 25);
    let dir = std::env::temp_dir().join(format!("ruchy-m7-false-{of}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, src) in FALSE_CASES {
        let p = dir.join(format!("{name}.ruchy"));
        std::fs::write(&p, src).unwrap();
        // A program that is refused for another reason would say nothing here.
        let checked = Command::new(bin()).arg("check").arg(&p).output().unwrap();
        let why = String::from_utf8_lossy(&checked.stderr);
        assert!(checked.status.success(), "`{name}`: {why}");
        let out = Command::new(bin())
            .args(["prove", "--strict"])
            .arg(&p)
            .output()
            .unwrap();
        assert!(
            !out.status.success(),
            "FALSE CONTRACT `{name}` WAS WRONGLY ACCEPTED BY `ruchy prove --strict`!\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
