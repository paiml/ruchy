//! Wave 52 (v5.52.0) Mega-Milestone:
//! 1. 220-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM folded `UnOp::Not` & IEEE-754 exact `f64`/`f32` identity peepholes (`* 1.0`, `/ 1.0`, `* -1.0`).
//! 3. Prover Power 37.0: symbolic double-negation cancellation `--x == x` in `vc::negated`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave52_direct_wasm_float_identity_peepholes_and_folded_not() {
    let src = r#"def scale (x : f64) : f64 :=
  let a := x * 1.0
  let b := a / 1.0
  let c := b * -1.0
  if !false then c else 0.0

def main : f64 := scale 3.5
"#;
    let wasm = direct(src);
    assert!(
        wasm.len() < 512,
        "expected compact wasm, got {}",
        wasm.len()
    );
    if let Some(out) = in_wasmtime(&wasm) {
        assert_eq!(out, "-3.5");
    }
}

#[test]
fn wave52_prover_power_37_double_negation_cancellation() {
    let src = r#"def check_neg (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let y := -(-x)
  let d := y - x
  if d == 0 then 10 / (d + 1) else 0

def main : Int := check_neg 7
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w52_vc37_{}.ruchy", std::process::id()));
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
            "Prover Power 37.0 did not prove div after double-negation: {s}"
        );
    }
}
