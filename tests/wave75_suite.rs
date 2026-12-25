//! Wave 75 (v5.75.0 — 450-Flagship-Sim + Prover Power 60.0 Diamond Milestone):
//! 1. 450-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (441..=450, 4-way parity).
//! 2. Direct WASM symmetric `Int` left-operand boundary comparison folding (`i64::MIN <= y`,
//!    `i64::MAX >= y`, `i64::MIN > y`, `i64::MAX < y`).
//! 3. Prover Power 60.0 (`src/vc.rs`): tautological type-range boundary comparisons in
//!    `vc::compared`, folding `n < 0 -> False` and `n >= 0 -> True` on `Nat` directly so
//!    `vc::join_val` preserves exact symbolic state across dead branches.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave75_direct_wasm_symmetric_int_boundary_cmp_folding() {
    let opt_src = r#"
def calc (x : Int) : Int :=
  let hi : Int := 9223372036854775807
  let a := if hi >= x then 40 else 999
  let b := if hi < x then 888 else 2
  a + b
def main : Int := calc 17
"#;
    let dyn_src = r#"
def calc (x : Int) (hi : Int) : Int :=
  let a := if hi >= x then 40 else 999
  let b := if hi < x then 888 else 2
  a + b
def main : Int := calc 17 9223372036854775807
"#;
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected symmetric Int boundary folded wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave75_prover_power_60_tautological_range_cmp_preserves_exact_state() {
    let src = r#"
def safe_nat_taut (n : Nat) : Int :=
  let mut d := 5
  if n < 0 then
    d := 0
  100 / d

def main : Int := safe_nat_taut 7
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "20");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not ((5 : Int) = (0 : Int)))"),
        "Prover Power 60.0 should preserve exact d == 5 across dead Nat < 0 branch, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w75_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 60.0 should prove all obligations:\n{stdout}"
        );
    }
}
