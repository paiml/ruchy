//! Wave 46 (v5.46.0) Mega-Milestone:
//! 1. 160-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `f64`/`f32` comparison constant folding & symbolic integer self-identity peepholes.
//! 3. Prover Power 31.0: symbolic additive & multiplicative identities (`x + 0`, `x - 0`, `x * 1`, `x * 0`).

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave46_direct_wasm_float_cmp_and_self_identity_folding() {
    let folded_big_dead = r#"def main : Int :=
  let a := 1.5 + 2.25
  let b := 3.0 + 0.5
  let x := if a > b then 100 else
    let mut s := 0
    for i in 0..50 do
      s := s + i * i + 7
    s
  let y := x - x
  let z := if y == y then x + y * 0 else 123456
  z
"#;
    let folded_small_dead = r#"def main : Int :=
  let a := 1.5 + 2.25
  let b := 3.0 + 0.5
  let x := if a > b then 100 else 0
  let y := x - x
  let z := if y == y then x + y * 0 else 0
  z
"#;
    let b_fold = direct(folded_big_dead);
    let b_small = direct(folded_small_dead);
    assert!(
        b_fold.len() < b_small.len() + 32,
        "expected float-cmp dead loop branch to be pruned: big={} vs small={}",
        b_fold.len(),
        b_small.len()
    );

    if let Some(out) = in_wasmtime(&b_fold) {
        assert_eq!(out, "100");
    }
}

#[test]
fn wave46_prover_power_31_symbolic_identities() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let a := j + 0
  let b := a * 1
  let c := b - 0
  let z := j * 0
  if c == z then v[c] else v[z]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w46_vc31_{}.ruchy", std::process::id()));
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
            "Prover Power 31.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
