//! Wave 65 (v5.65.0 — 350-Flagship-Sim + Prover Power 50.0 Golden Jubilee Milestone):
//! 1. 350-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM partial-tuple & named-record/variant known-field mismatch folding (`fold_fields_mismatch`).
//! 3. Prover Power 50.0 (`src/vc.rs`): structural equality decomposition (`fields_eq_prop`) for
//!    `Val::Fields` (tuples & records) and same-tag `Val::Variant`, letting Lean learn
//!    component equalities `x = 10 /\ y = 20` from `if (x, y) == (10, 20)`.

use crate::four::{lowered, proven, smaller};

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
    smaller(folded_src, dyn_src, "42");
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

    proven(src);
}
