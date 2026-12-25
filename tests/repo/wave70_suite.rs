//! Wave 70 (v5.70.0 — QUADRICENTENNIAL 400-FLAGSHIP-SIM MILESTONE):
//! 1. 400-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (391..=400, 4-way parity).
//! 2. Direct WASM single-element `zeros 1` / `fill 1 v` unrolled allocation fast-path (`src/wasm/emit.rs`),
//!    skipping loop control flow entirely.
//! 3. Prover Power 55.0 (`src/vc.rs`): chained constant-multiplier combining `(x * c1) * c2 -> x * (c1 * c2)`
//!    in `vc::arith`, composing with Prover Power 52.0 so `((x * 2) * 3) / 6` collapses directly to `x`.

use crate::four::{simplified, smaller};

#[test]
fn wave70_direct_wasm_single_elem_zeros_fill_fast_path() {
    let opt_src = r#"
def main : Int :=
  let a := zeros 1
  let b := fill 1 42
  b[0] + (if a[0] == 0.0 then 0 else 1)
"#;
    let dyn_src = r#"
def mk (n : Nat) : Int :=
  let a := zeros n
  let b := fill n 42
  b[0] + (if a[0] == 0.0 then 0 else 1)
def main : Int := mk 1
"#;
    smaller(opt_src, dyn_src, "42");
}

#[test]
fn wave70_prover_power_55_chained_const_mul_combining() {
    simplified(
        r#"
def safe_mul_chain (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let a := x * 2
  let b := a * 3
  let c := b / 6
  1000 / c

def main : Int := safe_mul_chain 10
"#,
        "100",
        &["(Not (v0 = (0 : Int)))"],
    );
}
