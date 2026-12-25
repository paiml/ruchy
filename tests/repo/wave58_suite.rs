//! Wave 58 (v5.58.0) Mega-Milestone:
//! 1. 280-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM inverted-empty-then `Op::If` optimization.
//! 3. Prover Power 43.0: `x * (-1)` canonical negation & double-negation cancellation in `vc::arith`.

use crate::four::bin;
use std::process::Command;

#[test]
fn wave58_prover_power_43_mul_neg_one_cancellation() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := x * (-1)
  let back := (-1) * neg
  let z := back - x
  100 / (z + 1)

def main : Int := safe_div 19
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w58_vc43_{}.ruchy", std::process::id()));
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
            "Prover Power 43.0 did not prove div after (-1) * (x * -1) - x: {s}"
        );
    }
}
