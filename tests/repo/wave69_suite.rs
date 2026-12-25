//! Wave 69 (v5.69.0 — 390-Flagship-Sim Milestone):
//! 1. 390-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM zero-length `zeros 0` / `fill 0 v` fast-path (`src/wasm/emit.rs`), emitting
//!    a bare 8-byte header allocation with zero fill loop.
//! 3. Prover Power 54.0 (`src/vc.rs`): chained constant-offset combining `(x +/- c1) +/- c2`
//!    in `vc::arith`, collapsing multi-step index shifts `(i + 1) + 1 - 2 -> i`.

use crate::four::{lowered, proven, smaller};

#[test]
fn wave69_direct_wasm_zero_len_zeros_fill_fast_path() {
    let opt_src = r#"
def main : Nat :=
  let a := zeros 0
  let b := fill 0 42
  a.len + b.len
"#;
    let dyn_src = r#"
def mk (n : Nat) : Nat :=
  let a := zeros n
  let b := fill n 42
  a.len + b.len
def main : Nat := mk 0
"#;
    smaller(opt_src, dyn_src, "0");
}

#[test]
fn wave69_prover_power_54_chained_const_offset_combining() {
    let src = r#"
def safe_chain (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let a := x + 3
  let b := a + 4
  let c := b - 7
  1000 / c

def main : Int := safe_chain 10
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "expected ((x + 3) + 4) - 7 to collapse to v0 in final div goal, got:\n{last_states}"
    );
    proven(src);
}
