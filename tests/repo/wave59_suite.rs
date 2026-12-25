//! Wave 59 (v5.59.0) Mega-Milestone:
//! 1. 290-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-variant `Op::IsVariant` constant folding & dead-branch elimination.
//! 3. Prover Power 44.0: `x / (-1) == -x` & `x % (-1) == 0` in `vc::divided`.

use crate::four::{proven, pruned};

#[test]
fn wave59_direct_wasm_known_variant_prunes_dead_match_arm() {
    pruned(
        r#"type Opt := | Empty | Val Int

def main : Int :=
  let v := Val 42
  match v
  | Val x => x
  | Empty =>
    let mut s := 0
    for i in 0..40 do
      s := s + i * 7 + 1
    s
"#,
        r#"type Opt := | Empty | Val Int

def main : Int :=
  let v := Val 42
  match v
  | Val x => x
  | Empty => 0
"#,
        "42",
    );
}

#[test]
fn wave59_prover_power_44_div_rem_neg_one() {
    proven(
        r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := x / (-1)
  let r := x % (-1)
  let z := neg + x + r
  100 / (z + 1)

def main : Int := safe_div 29
"#,
    );
}
