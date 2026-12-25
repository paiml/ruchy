//! Wave 72 (v5.72.0 — 420-Flagship-Sim Milestone):
//! 1. 420-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (411..=420, 4-way parity).
//! 2. Direct WASM unrolled `fill 2 v` loop-free fast-path (`src/wasm/prim_ops.rs`).
//! 3. Prover Power 57.0 (`src/vc.rs`): `(-k) + (x + k) == x` and `(-x) * (-c) == x * c`
//!    normalization in `vc::arith`, composing with Prover Power 52.0 so `((-x) * (-3)) / 3 -> x`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave72_direct_wasm_unrolled_fill_2_fast_path() {
    let opt_src = r#"
def main : Int :=
  let b := fill 2 21
  b[0] + b[1]
"#;
    let dyn_src = r#"
def mk (n : Nat) : Int :=
  let b := fill n 21
  b[0] + b[1]
def main : Int := mk 2
"#;
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected unrolled fill 2 wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave72_prover_power_57_neg_mul_neg_const_and_left_neg_add() {
    let src = r#"
def safe_double_sign (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let a := (-x) * (-3)
  let b := a / 3
  let c := (-k) + (b + k)
  1000 / c

def main : Int := safe_double_sign 10 7
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "expected ((-x)*(-3))/3 + (-k) + k to collapse to v0 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w72_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 57.0 should prove all obligations:\n{stdout}"
        );
    }
}
