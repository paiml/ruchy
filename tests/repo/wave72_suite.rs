//! Wave 72 (v5.72.0 — 420-Flagship-Sim Milestone):
//! 1. 420-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (411..=420, 4-way parity).
//! 2. Direct WASM unrolled `fill 2 v` loop-free fast-path (`src/wasm/prim_ops.rs`).
//! 3. Prover Power 57.0 (`src/vc.rs`): `(-k) + (x + k) == x` and `(-x) * (-c) == x * c`
//!    normalization in `vc::arith`, composing with Prover Power 52.0 so `((-x) * (-3)) / 3 -> x`.

use crate::four::{simplified, smaller};

#[test]
fn wave72_direct_wasm_unrolled_fill_2_fast_path() {
    let opt_src = r#"
def main : Int :=
  let b := fill 2 21
  b[0] + b[1]
"#;
    let dyn_src = r#"
def mk (n : Nat) : Int :=
  let b := fill n 21
  b[0] + b[1]
def main : Int := mk 2
"#;
    smaller(opt_src, dyn_src, "42");
}

#[test]
fn wave72_prover_power_57_neg_mul_neg_const_and_left_neg_add() {
    simplified(
        r#"
def safe_double_sign (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let a := (-x) * (-3)
  let b := a / 3
  let c := (-k) + (b + k)
  1000 / c

def main : Int := safe_double_sign 10 7
"#,
        "100",
        &["(Not (v0 = (0 : Int)))"],
    );
}
