//! Wave 68 (v5.68.0 — 380-Flagship-Sim Milestone):
//! 1. 380-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM bit-exact redundant `Op::Const` overwrite elision (`src/wasm/emit.rs`).
//! 3. Prover Power 53.0 (`src/vc.rs`): `strip_neg` + `x + (-y) -> x - y` / `x - (-y) -> x + y`
//!    normalization & inverse cancellation `(x + k) + (-k) == x` and `(x - k) - (-k) == x`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave68_direct_wasm_redundant_const_elision() {
    let opt_src = r#"
def main : Int :=
  let mut x := 42
  x := 42
  x := 42
  x
"#;
    let diff_src = r#"
def main : Int :=
  let mut x := 10
  x := 20
  x := 42
  x
"#;
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let diff_wasm = direct(diff_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < diff_wasm.len(),
        "expected redundant-const elided wasm ({}) < distinct-const ({})",
        opt_wasm.len(),
        diff_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave68_prover_power_53_add_sub_neg_normalization() {
    let src = r#"
def safe_neg_cancel (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let nk := -k
  let a := (x + k) + nk
  let b := (x - k) - nk
  1000 / (a + b)

def main : Int := safe_neg_cancel 10 7
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "50");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(v0 * (2 : Int))") || last_states.contains("(v0 + v0)"),
        "expected (x+k)+(-k) and (x-k)-(-k) to both cancel to v0, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w68_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 53.0 should prove all obligations:\n{stdout}"
        );
    }
}
