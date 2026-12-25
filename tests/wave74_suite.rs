//! Wave 74 (v5.74.0 — 440-Flagship-Sim Milestone + `src/vc_alg.rs` Modularization):
//! 1. 440-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (431..=440, 4-way parity).
//! 2. Direct WASM tautological `Nat`/`Fin` (`x >= 0`, `x < 0`, `0 <= x`, `0 > x`) & `Int`
//!    (`i64::MIN`/`i64::MAX`) boundary comparison folding with dead-branch elimination.
//! 3. Extracted `src/vc_alg.rs` (~195 LOC) from `src/vc.rs` (shrinking `vc.rs` to ~1,710 LOC) +
//!    Prover Power 59.0: exact `(q * k) / (-k) == -q` & `(q * k) % (-k) == 0` in `vc::divided`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave74_direct_wasm_tautological_nat_boundary_cmp_folding() {
    let opt_src = r#"
def calc (n : Nat) : Nat :=
  let a : Nat := if n >= 0 then 40 else 999
  let b : Nat := if n < 0 then 888 else 2
  a + b + n
def main : Nat := calc 0
"#;
    let dyn_src = r#"
def calc (n : Nat) (k : Nat) : Nat :=
  let a : Nat := if n >= k then 40 else 999
  let b : Nat := if n < k then 888 else 2
  a + b + n
def main : Nat := calc 0 0
"#;
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected folded Nat boundary cmp wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave74_prover_power_59_mul_div_neg_divisor_cancellation() {
    let src = r#"
def safe_neg_k (x : Int) (k : Int) : Int
  requires x > 0 && x < 100 && k > 0 && k < 100 :=
  let p := x * k
  let q := p / (-k)
  let r := p % (-k)
  1000 / (q + r)

def main : Int := safe_neg_k 10 5
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "-100");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w74_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 59.0 should prove all obligations:\n{stdout}"
        );
    }
}
