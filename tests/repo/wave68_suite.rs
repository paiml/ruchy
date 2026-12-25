//! Wave 68 (v5.68.0 — 380-Flagship-Sim Milestone):
//! 1. 380-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM bit-exact redundant `Op::Const` overwrite elision (`src/wasm/emit.rs`).
//! 3. Prover Power 53.0 (`src/vc.rs`): `strip_neg` + `x + (-y) -> x - y` / `x - (-y) -> x + y`
//!    normalization & inverse cancellation `(x + k) + (-k) == x` and `(x - k) - (-k) == x`.

use crate::four::{simplified, smaller};

#[test]
fn wave68_direct_wasm_redundant_const_elision() {
    let opt_src = r#"
def main : Int :=
  let mut x := 42
  x := 42
  x := 42
  x
"#;
    let diff_src = r#"
def main : Int :=
  let mut x := 10
  x := 20
  x := 42
  x
"#;
    smaller(opt_src, diff_src, "42");
}

#[test]
fn wave68_prover_power_53_add_sub_neg_normalization() {
    simplified(
        r#"
def safe_neg_cancel (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let nk := -k
  let a := (x + k) + nk
  let b := (x - k) - nk
  1000 / (a + b)

def main : Int := safe_neg_cancel 10 7
"#,
        "50",
        &["(v0 * (2 : Int))", "(v0 + v0)"],
    );
}
