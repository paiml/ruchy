//! Wave 67 (v5.67.0 — 370-Flagship-Sim Milestone):
//! 1. 370-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM bit-exact `Op::SetField` no-op elision when writing the same constant bit
//!    pattern already stored at field `idx`.
//! 3. Prover Power 52.0 (`src/vc.rs`): exact `(q * k) / k == q` and `(q * k) % k == 0`
//!    (and `(k * q)`) cancellation in `vc::divided`.

use crate::four::{lowered, proven, smaller};

#[test]
fn wave67_direct_wasm_noop_setfield_elision() {
    let opt_src = r#"
type Pair := { a : Int, b : Int }
def calc (x : Int) : Int :=
  let mut p : Pair := { a := 10, b := 32 }
  p.a := 10
  p.b := 32
  p.a + p.b + x
def main : Int := calc 0
"#;
    let dyn_src = r#"
type Pair := { a : Int, b : Int }
def calc (x : Int) (y : Int) (z : Int) : Int :=
  let mut p : Pair := { a := 10, b := 32 }
  p.a := y
  p.b := z
  p.a + p.b + x
def main : Int := calc 0 10 32
"#;
    smaller(opt_src, dyn_src, "42");
}

#[test]
fn wave67_prover_power_52_mul_div_rem_cancellation() {
    let src = r#"
def safe_scale (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let p := x * 7
  let q := p / 7
  let r := p % 7
  1000 / (q + r)

def main : Int := safe_scale 10
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    proven(src);
}
