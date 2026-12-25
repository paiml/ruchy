//! Wave 65 (v5.65.0 — 350-Flagship-Sim + Prover Power 50.0 Golden Jubilee Milestone):
//! 1. 350-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM partial-tuple & named-record/variant known-field mismatch folding (`fold_fields_mismatch`).
//! 3. Prover Power 50.0 (`src/vc.rs`): structural equality decomposition (`fields_eq_prop`) for
//!    `Val::Fields` (tuples & records) and same-tag `Val::Variant`, letting Lean learn
//!    component equalities `x = 10 /\ y = 20` from `if (x, y) == (10, 20)`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave65_direct_wasm_partial_tuple_and_record_mismatch_folding() {
    let folded_src = r#"
type Pt := { x : Int, y : Int }
def check_mismatch (d : Int) : Int :=
  let t1 := (1, d)
  let t2 := (2, d)
  let p1 : Pt := { x := 10, y := d }
  let p2 : Pt := { x := 20, y := d }
  let a := if t1 == t2 then 999 else 40
  let b := if p1 == p2 then 888 else 2
  a + b
def main : Int := check_mismatch 7
"#;
    let dyn_src = r#"
type Pt := { x : Int, y : Int }
def check_mismatch (t1 : (Int, Int)) (t2 : (Int, Int)) (p1 : Pt) (p2 : Pt) : Int :=
  let a := if t1 == t2 then 999 else 40
  let b := if p1 == p2 then 888 else 2
  a + b
def main : Int :=
  let p1 : Pt := { x := 10, y := 7 }
  let p2 : Pt := { x := 20, y := 7 }
  check_mismatch (1, 7) (2, 7) p1 p2
"#;
    let module = lowered(folded_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let folded_wasm = direct(folded_src);
    let dyn_wasm = direct(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected partial-mismatch folded wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&folded_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave65_prover_power_50_structural_tuple_and_variant_eq_decomposition() {
    let src = r#"
type BoxI := | Wrap Int
def safe_struct_eq (x : Int) (y : Int) : Int :=
  let p := (x, y)
  let q := (10, 20)
  if p == q then
    let b1 := Wrap x
    let b2 := Wrap 10
    if b1 == b2 then
      1000 / (x + y)
    else
      0
  else
    1

def main : Int := safe_struct_eq 10 20
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "33");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w65_vc_{}.ruchy", std::process::id()));
        std::fs::write(&tmp, src).expect("write");
        let out = Command::new(bin())
            .env("RUCHY_LEAN", &lean)
            .args(["prove", tmp.to_str().unwrap()])
            .output()
            .expect("prove");
        let _ = std::fs::remove_file(&tmp);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && !stdout.contains("unproven") && !stdout.contains("0 proven"),
            "Prover Power 50.0 should prove 1000 / (x + y) via (x, y) == (10, 20):\n{stdout}"
        );
    }
}
