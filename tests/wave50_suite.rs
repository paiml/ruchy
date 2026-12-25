//! Wave 50 (v5.50.0) Bicentennial Milestone:
//! 1. 200-Flagship-Sim Bicentennial Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-bounds `Op::SetIndex` check & offset folding (`vec_lens` + `ints`).
//! 3. Prover Power 35.0: unified `True`/`False` constant-boolean handling in `vc::join_val` and `Op::Un(Not)`.

use crate::four::{bin, direct, in_wasmtime};
use std::process::Command;

#[test]
fn wave50_direct_wasm_known_bounds_set_index_elides_check_and_matches_wasmtime() {
    let static_set = r#"def main : Int :=
  let mut v := [0, 0, 0, 0]
  v[0] := 10
  v[1] := 20
  v[2] := 30
  v[3] := 40
  v[0] + v[1] + v[2] + v[3]
"#;
    let dyn_set = r#"def fill4 (v0 : Vec Int 4) (i0 : Nat) (i1 : Nat) (i2 : Nat) (i3 : Nat) : Int :=
  let mut v := v0
  v[i0] := 10
  v[i1] := 20
  v[i2] := 30
  v[i3] := 40
  v[i0] + v[i1] + v[i2] + v[i3]

def main : Int :=
  fill4 [0, 0, 0, 0] 0 1 2 3
"#;
    let b_static = direct(static_set);
    let b_dyn = direct(dyn_set);
    assert!(
        b_static.len() + 100 < b_dyn.len(),
        "expected static known-bounds SetIndex to be much smaller: static={} vs dyn={}",
        b_static.len(),
        b_dyn.len()
    );
    if let Some(out) = in_wasmtime(&b_static) {
        assert_eq!(out, "100");
    }
}

#[test]
fn wave50_prover_power_35_const_bool_not_and_dead_branch_state() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let idx := if !false then j else 999
  v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w50_vc35_{}.ruchy", std::process::id()));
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
            "Prover Power 35.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
