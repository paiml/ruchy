//! Wave 73 (v5.73.0 — 430-Flagship-Sim Milestone):
//! 1. 430-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (421..=430, 4-way parity).
//! 2. Direct WASM unified loop-free unrolled `zeros(1..=4)` & `fill(1..=4)` fast-path (`src/wasm/prim_ops.rs`).
//! 3. Prover Power 58.0 (`src/vc.rs`): exact `(-x) / x == -1`, `x / (-x) == -1`, and
//!    `(-(q * k)) / k == -q` / `(-(q * k)) % k == 0` in `vc::divided`.

use crate::four::{lowered, proven, smaller};

#[test]
fn wave73_direct_wasm_unrolled_zeros_fill_4_fast_path() {
    let opt_src = r#"
def main : Int :=
  let a := zeros 4
  let b := fill 4 10
  b[0] + b[1] + b[2] + b[3] + (if a[3] == 0.0 then 2 else 0)
"#;
    let dyn_src = r#"
def mk (n : Nat) : Int :=
  let a := zeros n
  let b := fill n 10
  b[0] + b[1] + b[2] + b[3] + (if a[3] == 0.0 then 2 else 0)
def main : Int := mk 4
"#;
    smaller(opt_src, dyn_src, "42");
}

#[test]
fn wave73_prover_power_58_neg_self_and_neg_mul_div_cancellation() {
    let src = r#"
def safe_neg_div (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let m1 := (-x) / x
  let r1 := (-x) % x
  let m2 := x / (-x)
  let q := (-(x * 5)) / 5
  1000 / (m1 + m2 + r1 + q)

def main : Int := safe_neg_div 10
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "-83");

    proven(src);
}
