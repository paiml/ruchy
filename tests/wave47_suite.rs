//! Wave 47 (v5.47.0) Mega-Milestone:
//! 1. 170-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM constant-folded scalar conversions (`int_to_f64`, `f64_to_f32`, `f32_to_f64`, `nat`).
//! 3. Prover Power 32.0: dead-branch exact state preservation in `vc::join_val`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave47_direct_wasm_folded_scalar_conversions_prune_dead_branch() {
    let big_dead = r#"def main : Int :=
  let a := int_to_f64 7
  let b := f64_to_f32 (a + 0.5)
  let c := f32_to_f64 b
  if c == 7.5 then 42 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 3 + 1
    s
"#;
    let small_dead = r#"def main : Int :=
  let a := int_to_f64 7
  let b := f64_to_f32 (a + 0.5)
  let c := f32_to_f64 b
  if c == 7.5 then 42 else 0
"#;
    let b_big = direct(big_dead);
    let b_small = direct(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected folded int_to_f64/f64_to_f32/f32_to_f64 to prune dead loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Some(out) = in_wasmtime(&b_big) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave47_prover_power_32_dead_branch_exact_state() {
    let src = r#"def choose (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let idx := if 2 + 2 == 4 then j else 999
  v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w47_vc32_{}.ruchy", std::process::id()));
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
            "Prover Power 32.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
