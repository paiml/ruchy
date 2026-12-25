//! Wave 54 (v5.54.0) Mega-Milestone:
//! 1. 240-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-bounds `Op::Prim("fin")` check elision & constant propagation.
//! 3. Prover Power 39.0: boolean double-negation cancellation `!!p -> p` in `vc.rs`.

use crate::four::{direct, in_wasmtime, proven};

#[test]
fn wave54_direct_wasm_known_bounds_fin_elision() {
    let static_fin = r#"def main : Int :=
  let v := [10, 20, 30, 40]
  let i := fin v 2
  v[nat i]
"#;
    let wasm = direct(static_fin);
    assert!(
        wasm.len() < 400,
        "expected compact wasm, got {}",
        wasm.len()
    );
    if let Some(out) = in_wasmtime(&wasm) {
        assert_eq!(out, "30");
    }
}

#[test]
fn wave54_prover_power_39_boolean_double_negation() {
    let src = r#"def pick (v : Vec Int 4) (i : Nat) : Int :=
  let ok := !(!(i < 4))
  if ok then v[i] else 0

def main : Int := 0
"#;
    proven(src);
}
