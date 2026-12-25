//! Wave 58 (v5.58.0) Mega-Milestone:
//! 1. 280-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM inverted-empty-then `Op::If` optimization.
//! 3. Prover Power 43.0: `x * (-1)` canonical negation & double-negation cancellation in `vc::arith`.

use crate::four::proven;

#[test]
fn wave58_prover_power_43_mul_neg_one_cancellation() {
    proven(
        r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := x * (-1)
  let back := (-1) * neg
  let z := back - x
  100 / (z + 1)

def main : Int := safe_div 19
"#,
    );
}
