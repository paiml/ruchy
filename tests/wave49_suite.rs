//! Wave 49 (v5.49.0) Mega-Milestone:
//! 1. 190-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-bounds `Op::Index` check & address folding (`vec_lens` + `ints`).
//! 3. Prover Power 34.0: exact symbolic `x / x == 1` and `x % x == 0` in `vc::divided`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave49_direct_wasm_known_bounds_index_elides_check_and_matches_wasmtime() {
    let static_idx = r#"def main : Int :=
  let v := [11, 22, 33, 44, 55]
  v[0] + v[1] + v[2] + v[3] + v[4]
"#;
    let dyn_idx = r#"def read5 (v : Vec Int 5) (i0 : Nat) (i1 : Nat) (i2 : Nat) (i3 : Nat) (i4 : Nat) : Int :=
  v[i0] + v[i1] + v[i2] + v[i3] + v[i4]

def main : Int :=
  let v := [11, 22, 33, 44, 55]
  read5 v 0 1 2 3 4
"#;
    let b_static = direct(static_idx);
    let b_dyn = direct(dyn_idx);
    assert!(
        b_static.len() + 80 < b_dyn.len(),
        "expected static known-bounds indexing to be much smaller: static={} vs dyn={}",
        b_static.len(),
        b_dyn.len()
    );
    if let Some(out) = in_wasmtime(&b_static) {
        assert_eq!(out, "165");
    }
}

#[test]
fn wave49_prover_power_34_self_div_and_self_rem() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i + 1
  let one := j / j
  let zero := j % j
  if zero == 0 then v[one] else v[zero]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w49_vc34_{}.ruchy", std::process::id()));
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
            "Prover Power 34.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
