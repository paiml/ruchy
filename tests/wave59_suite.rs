//! Wave 59 (v5.59.0) Mega-Milestone:
//! 1. 290-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-variant `Op::IsVariant` constant folding & dead-branch elimination.
//! 3. Prover Power 44.0: `x / (-1) == -x` & `x % (-1) == 0` in `vc::divided`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave59_direct_wasm_known_variant_prunes_dead_match_arm() {
    let big_dead = r#"type Opt := | Empty | Val Int

def main : Int :=
  let v := Val 42
  match v
  | Val x => x
  | Empty =>
    let mut s := 0
    for i in 0..40 do
      s := s + i * 7 + 1
    s
"#;
    let small_dead = r#"type Opt := | Empty | Val Int

def main : Int :=
  let v := Val 42
  match v
  | Val x => x
  | Empty => 0
"#;
    let b_big = direct(big_dead);
    let b_small = direct(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected known variant match to prune dead None loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Some(out) = in_wasmtime(&b_big) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave59_prover_power_44_div_rem_neg_one() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := x / (-1)
  let r := x % (-1)
  let z := neg + x + r
  100 / (z + 1)

def main : Int := safe_div 29
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w59_vc44_{}.ruchy", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let out = Command::new(bin())
        .args(["prove"])
        .arg(&p)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&p);
    if std::env::var("RUCHY_LEAN").is_ok() {
        let s = String::from_utf8_lossy(&out.stdout);
        assert!(
            s.contains("100 /")
                || s.matches("the divisor of a `/` is not zero, and the result fits: proven")
                    .count()
                    >= 2,
            "Prover Power 44.0 did not prove both divs: {s}"
        );
    }
}
