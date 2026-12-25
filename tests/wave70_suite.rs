//! Wave 70 (v5.70.0 — QUADRICENTENNIAL 400-FLAGSHIP-SIM MILESTONE):
//! 1. 400-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (391..=400, 4-way parity).
//! 2. Direct WASM single-element `zeros 1` / `fill 1 v` unrolled allocation fast-path (`src/wasm/emit.rs`),
//!    skipping loop control flow entirely.
//! 3. Prover Power 55.0 (`src/vc.rs`): chained constant-multiplier combining `(x * c1) * c2 -> x * (c1 * c2)`
//!    in `vc::arith`, composing with Prover Power 52.0 so `((x * 2) * 3) / 6` collapses directly to `x`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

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
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected unrolled 1-elem zeros/fill wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave70_prover_power_55_chained_const_mul_combining() {
    let src = r#"
def safe_mul_chain (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let a := x * 2
  let b := a * 3
  let c := b / 6
  1000 / c

def main : Int := safe_mul_chain 10
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "expected ((x * 2) * 3) / 6 to collapse to v0 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w70_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 55.0 should prove all obligations:\n{stdout}"
        );
    }
}
