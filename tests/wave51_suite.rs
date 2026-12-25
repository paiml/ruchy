//! Wave 51 (v5.51.0) Mega-Milestone:
//! 1. 210-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM zero-trip `Op::For` loop elimination + `f64`/`f32` `BinOp::Rem` constant folding.
//! 3. Prover Power 36.0: zero-trip `Op::For` exact state & fact preservation in `vc::counted`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave51_direct_wasm_zero_trip_for_elision_and_float_rem_fold() {
    let zero_trip_big = r#"def main : f64 :=
  let mut x := 7.5 % 2.0
  for i in 5..5 do
    x := x + int_to_f64 (i * i * i + 17)
    x := x * 1.25 - 0.5
  x
"#;
    let one_trip_same = zero_trip_big.replace("5..5", "5..6");
    let b_big = direct(zero_trip_big);
    let b_one = direct(&one_trip_same);
    assert!(
        b_big.len() + 60 < b_one.len(),
        "expected zero-trip for loop to be much smaller than 1-trip: zero={} vs one={}",
        b_big.len(),
        b_one.len()
    );
    if let Some(out) = in_wasmtime(&b_big) {
        assert_eq!(out, "1.5");
    }
}

#[test]
fn wave51_prover_power_36_zero_trip_for_preserves_state() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let mut idx := nat i
  for k in 3..3 do
    idx := 999
  v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w51_vc36_{}.ruchy", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let out = Command::new(bin())
        .args(["prove", "--strict"])
        .arg(&p)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&p);
    if std::env::var("RUCHY_LEAN").is_ok() {
        assert!(
            out.status.success(),
            "Prover Power 36.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
