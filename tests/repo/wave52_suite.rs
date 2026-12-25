//! Wave 52 (v5.52.0) Mega-Milestone:
//! 1. 220-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM folded `UnOp::Not` & IEEE-754 exact `f64`/`f32` identity peepholes (`* 1.0`, `/ 1.0`, `* -1.0`).
//! 3. Prover Power 37.0: symbolic double-negation cancellation `--x == x` in `vc::negated`.

use crate::four::{direct, in_wasmtime, proven};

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
    proven(
        r#"def check_neg (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let y := -(-x)
  let d := y - x
  if d == 0 then 10 / (d + 1) else 0

def main : Int := check_neg 7
"#,
    );
}
