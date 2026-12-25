//! Wave 62 (v5.62.0 — 320-Flagship-Sim Milestone):
//! 1. 320-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-vector `sum` constant folding (`fold_vec_sum`) with IEEE-754 left-to-right
//!    bit-exact accumulation and zero runtime loop.
//! 3. Prover Power 47.0 (`src/vc.rs`): balanced `(Not (Not p))` -> `p` and boolean literal
//!    negation directly inside `vc::not()`, eliminating nested double-negations across `if !c`
//!    and `!!p` contracts.

use crate::four::{bin, direct, lowered};
use std::process::Command;

#[test]
fn wave62_direct_wasm_known_vec_sum_folding() {
    let folded_src = r#"
def main : f64 :=
  let mut a := [1.25, 2.5, 3.75, 4.5]
  a[1] := 6.5
  let b := fill 4 0.5
  sum a + sum b
"#;
    let dyn_src = r#"
def calc (a0 : Vec f64 ?) (b : Vec f64 ?) : f64 :=
  let mut a := a0
  a[1] := 6.5
  sum a + sum b
def main : f64 :=
  calc [1.25, 2.5, 3.75, 4.5] (fill 4 0.5)
"#;
    let module = lowered(folded_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "18.0");

    let folded_wasm = direct(folded_src);
    let dyn_wasm = direct(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded known-vec-sum wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w62_sum_{}.wasm", std::process::id()));
        std::fs::write(&wp, &folded_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        let w = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert!(w == "18" || w == "18.0", "unexpected wasm output: {w}");
    }
}

#[test]
fn wave62_prover_power_47_balanced_double_not_cancellation() {
    let src = r#"
def safe_double_not (x : Int) : Int :=
  if !(x == 0) then
    100 / x
  else
    0

def main : Int := safe_double_not 5
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "20");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let lean_text = format!("{goals:?}");
    assert!(
        !lean_text.contains("(Not (Not "),
        "expected no nested (Not (Not ...)) in Lean VC:\n{lean_text}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w62_vc_{}.ruchy", std::process::id()));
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
            "expected all obligations proven, got:\n{stdout}"
        );
    }
}
