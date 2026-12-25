//! Wave 57 (v5.57.0) Mega-Milestone:
//! 1. 270-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM empty `Op::If` elision (preserving `ConstEnv`).
//! 3. Prover Power 42.0: canonical `0 - y` negation normalization in `vc::arith`.

use crate::four::proven;

#[test]
fn wave57_prover_power_42_zero_sub_canonical_negation() {
    proven(
        r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := 0 - x
  let z := neg + x
  100 / (z + 1)

def main : Int := safe_div 23
"#,
    );
}
