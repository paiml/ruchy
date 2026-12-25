//! Wave 57 (v5.57.0) Mega-Milestone:
//! 1. 270-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM empty `Op::If` elision (preserving `ConstEnv`).
//! 3. Prover Power 42.0: canonical `0 - y` negation normalization in `vc::arith`.

use crate::four::bin;
use std::process::Command;

#[test]
fn wave57_prover_power_42_zero_sub_canonical_negation() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := 0 - x
  let z := neg + x
  100 / (z + 1)

def main : Int := safe_div 23
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w57_vc42_{}.ruchy", std::process::id()));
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
            "Prover Power 42.0 did not prove div after (0 - x) + x: {s}"
        );
    }
}
