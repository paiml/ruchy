//! Wave 77 (v5.77.0): 470-Flagship-Sim Milestone — Biophysics, Chem & Epidemiology
//! + Direct WASM `sum` f32 Constant Folding & Loop-Free `sum(1..=4)` Unrolling
//! + Prover Power 62.0 (`combine_like_terms` linear combination folding).

use crate::four::{bin, direct, lowered};
use std::process::Command;

#[test]
fn direct_wasm_sum_unrolled_small_vec_parity() {
    let src = r#"
def tri_sum (a : f64) (b : f64) (c : f64) : f64 :=
  let xs : Vec f64 3 := [a, b, c]
  sum xs

def main : f64 := tri_sum 1.25 2.5 3.75
"#;
    let bytes = direct(src);
    assert!(
        bytes.len() < 700,
        "expected loop-free unrolled sum(3) wasm, got {}",
        bytes.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w77_sum3_{}.wasm", std::process::id()));
        std::fs::write(&tmp, &bytes).unwrap();
        let out = Command::new(&wt)
            .args(["run", "--invoke", "main", tmp.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&tmp);
        assert!(out.status.success(), "wasmtime failed: {:?}", out);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "7.5");
    }
}

#[test]
fn prover_power_62_combine_like_terms_linear_folding() {
    let src = r#"
def safe_linear (x : Int) : Int requires x >= 1 && x <= 100 :=
  let a : Int := x * 3
  let b : Int := x * 2
  let d : Int := a - b
  1000 / d

def main : Int := safe_linear 25
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "40");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "Prover Power 62.0 should fold (x * 3) - (x * 2) -> x, got:
{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w77_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 62.0 should prove all obligations:
{stdout}"
        );
    }
}
