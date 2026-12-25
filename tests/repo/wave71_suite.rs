//! Wave 71 (v5.71.0 — 410-Flagship-Sim Milestone + `src/wasm/prim_ops.rs` Modularization):
//! 1. 410-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (401..=410, 4-way parity).
//! 2. Extracted `src/wasm/prim_ops.rs` (~308 LOC) from `src/wasm/emit.rs` (shrinking `emit.rs`
//!    to 1,676 LOC, well below the 2,000 LOC cap) + unrolled `zeros 2` loop-free fast-path.
//! 3. Prover Power 56.0 (`src/vc.rs`): `x - (x - y) == y`, `x - (x + y) == -y`, and
//!    `x - (y + x) == -y` cancellation in `vc::arith`.

use crate::four::{simplified, smaller};

#[test]
fn wave71_direct_wasm_unrolled_zeros_2_fast_path() {
    let opt_src = r#"
def main : f64 :=
  let mut a := zeros 2
  a[0] := 1.5
  a[0] + a[1]
"#;
    let dyn_src = r#"
def mk (n : Nat) : f64 :=
  let mut a := zeros n
  a[0] := 1.5
  a[0] + a[1]
def main : f64 := mk 2
"#;
    smaller(opt_src, dyn_src, "1.5");
}

#[test]
fn wave71_prover_power_56_sub_nested_sub_add_cancellation() {
    simplified(
        r#"
def safe_rem_diff (n : Int) (k : Int) : Int
  requires n > 0 && n < 1000 && k > 0 && k < 1000 :=
  let rem := n - k
  let used := n - rem
  1000 / used

def main : Int := safe_rem_diff 50 10
"#,
        "100",
        &["(Not (v1 = (0 : Int)))"],
    );
}
