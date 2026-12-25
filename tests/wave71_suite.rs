//! Wave 71 (v5.71.0 — 410-Flagship-Sim Milestone + `src/wasm/prim_ops.rs` Modularization):
//! 1. 410-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (401..=410, 4-way parity).
//! 2. Extracted `src/wasm/prim_ops.rs` (~308 LOC) from `src/wasm/emit.rs` (shrinking `emit.rs`
//!    to 1,676 LOC, well below the 2,000 LOC cap) + unrolled `zeros 2` loop-free fast-path.
//! 3. Prover Power 56.0 (`src/vc.rs`): `x - (x - y) == y`, `x - (x + y) == -y`, and
//!    `x - (y + x) == -y` cancellation in `vc::arith`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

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
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "1.5");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected unrolled zeros 2 wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "1.5");
    }
}

#[test]
fn wave71_prover_power_56_sub_nested_sub_add_cancellation() {
    let src = r#"
def safe_rem_diff (n : Int) (k : Int) : Int
  requires n > 0 && n < 1000 && k > 0 && k < 1000 :=
  let rem := n - k
  let used := n - rem
  1000 / used

def main : Int := safe_rem_diff 50 10
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v1 = (0 : Int)))"),
        "expected n - (n - k) to collapse to v1 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w71_vc_{}.ruchy", std::process::id()));
        std::fs::write(&tmp, src).expect("write");
        let out = Command::new(bin())
            .env("RUCHY_LEAN", &lean)
            .args(["prove", tmp.to_str().unwrap()])
            .output()
            .expect("prove");
        let _ = std::fs::remove_file(&tmp);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && !stdout.contains("unproven") && !stdout.contains("0 proven"),
            "Prover Power 56.0 should prove all obligations:\n{stdout}"
        );
    }
}
