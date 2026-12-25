//! Wave 66 (v5.66.0 — 360-Flagship-Sim Milestone):
//! 1. 360-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM symbolic `lo == hi` zero-trip `Op::For` elision + bit-exact `Op::SetIndex`
//!    no-op elision when writing the same constant bit pattern already stored at `a[i]`.
//! 3. Prover Power 51.0 (`src/vc.rs`): symbolic zero-trip `Op::For` (`l.text == h.text`) in
//!    `vc::counted`, preserving exact pre-loop state & facts for any symbolic `n`.

use crate::four::{lowered, proven, smaller};

#[test]
fn wave66_direct_wasm_symbolic_zero_trip_for_and_noop_setindex() {
    let opt_src = r#"
def calc (n : Int) : Int :=
  let mut v := fill 8 5
  v[2] := 5
  v[4] := 5
  for _i in n..n do
    v[0] := 99
  v[2] + v[4] + n
def main : Int := calc 32
"#;
    let dyn_src = r#"
def calc (n : Int) (m : Int) (x : Int) : Int :=
  let mut v := fill 8 5
  v[2] := x
  v[4] := x
  for _i in n..m do
    v[0] := 99
  v[2] + v[4] + n
def main : Int := calc 32 32 5
"#;
    smaller(opt_src, dyn_src, "42");
}

#[test]
fn wave66_prover_power_51_symbolic_zero_trip_for() {
    let src = r#"
def safe_sym_zero (n : Int) : Int :=
  let mut d := 5
  for _i in n..n do
    d := 0
  100 / d

def main : Int := safe_sym_zero 17
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "20");

    proven(src);
}
