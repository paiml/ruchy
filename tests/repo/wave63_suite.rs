//! Wave 63 (v5.63.0 — 330-Flagship-Sim Milestone):
//! 1. 330-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-length `Vec` structural `==`/`!=` constant folding (`fold_vec_eq`)
//!    and `Op::Loop`/`Op::For` dead-continue elision (`if exited.is_none()`).
//! 3. Prover Power 48.0 (`src/vc.rs`): known-different-length `Val::Vector` `==`/`!=` folding
//!    in `vc::compared` so unreachable branches guarded by mismatched vector lengths prove vacuously.

use crate::four::{lowered, proven, smaller};

#[test]
fn wave63_direct_wasm_known_vec_eq_and_dead_branch_folding() {
    let folded_src = r#"
def main : Int :=
  let a : Vec Int ? := [1, 2, 3]
  let b : Vec Int ? := [1, 2, 3]
  let c : Vec Int ? := [1, 2]
  let x := if a == b then 40 else 999
  let y := if a == c then 888 else 2
  x + y
"#;
    let dyn_src = r#"
def cmp (a : Vec Int ?) (b : Vec Int ?) (c : Vec Int ?) : Int :=
  let x := if a == b then 40 else 999
  let y := if a == c then 888 else 2
  x + y
def main : Int :=
  cmp [1, 2, 3] [1, 2, 3] [1, 2]
"#;
    smaller(folded_src, dyn_src, "42");
}

#[test]
fn wave63_prover_power_48_mismatched_vec_len_eq_vacuous() {
    let src = r#"
def safe_mismatch (x : Int) : Int :=
  let a : Vec Int ? := [x, 1]
  let b : Vec Int ? := [x, 1, 2]
  if a == b then
    100 / 0
  else
    42

def main : Int := safe_mismatch 7
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    proven(src);
}
