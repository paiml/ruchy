//! Wave 56 (v5.56.0) Mega-Milestone:
//! 1. 260-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `Ty::Bool` equality/inequality constant & reflexive folding (`b == b`, `true == false`).
//! 3. Prover Power 41.0: additive inverse cancellation `x + (-x) == 0` in `vc::arith`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave56_direct_wasm_bool_reflexive_eq_prunes_dead_branch() {
    let big_dead = r#"def pick (flag : Bool) : Int :=
  if flag == flag then 55 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 7 + 1
    s

def main : Int := pick false
"#;
    let small_dead = r#"def pick (flag : Bool) : Int :=
  if flag == flag then 55 else 0

def main : Int := pick false
"#;
    let b_big = direct(big_dead);
    let b_small = direct(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected flag == flag to prune dead loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Some(out) = in_wasmtime(&b_big) {
        assert_eq!(out, "55");
    }
}

#[test]
fn wave56_prover_power_41_additive_inverse_cancellation() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let z := x + (-x)
  100 / (z + 1)

def main : Int := safe_div 17
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w56_vc41_{}.ruchy", std::process::id()));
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
            s.contains("the divisor of a `/` is not zero, and the result fits: proven"),
            "Prover Power 41.0 did not prove div after x + (-x): {s}"
        );
    }
}
