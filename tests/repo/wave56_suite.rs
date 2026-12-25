//! Wave 56 (v5.56.0) Mega-Milestone:
//! 1. 260-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `Ty::Bool` equality/inequality constant & reflexive folding (`b == b`, `true == false`).
//! 3. Prover Power 41.0: additive inverse cancellation `x + (-x) == 0` in `vc::arith`.

use crate::four::{proven, pruned};

#[test]
fn wave56_direct_wasm_bool_reflexive_eq_prunes_dead_branch() {
    pruned(
        r#"def pick (flag : Bool) : Int :=
  if flag == flag then 55 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 7 + 1
    s

def main : Int := pick false
"#,
        r#"def pick (flag : Bool) : Int :=
  if flag == flag then 55 else 0

def main : Int := pick false
"#,
        "55",
    );
}

#[test]
fn wave56_prover_power_41_additive_inverse_cancellation() {
    proven(
        r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let z := x + (-x)
  100 / (z + 1)

def main : Int := safe_div 17
"#,
    );
}
