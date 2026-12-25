//! Wave 61 (v5.61.0 — 310-Flagship-Sim Milestone):
//! 1. 310-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-vector-element constant folding (`Op::List`, `zeros`, `fill`,
//!    `Op::SetIndex`, `Op::Index`) with zero bounds check & zero heap load.
//! 3. Prover Power 46.0 (`src/vc.rs`): O(N) short-circuit `&&` / `||` boolean join in
//!    `vc::join_val`, eliminating exponential 2^N Lean VC blowup on multi-clause contracts.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave61_direct_wasm_known_vec_elem_folding() {
    let folded_src = r#"
def main : Int :=
  let mut a := [10, 20, 30, 40]
  a[2] := 99
  let b := fill 8 5
  a[0] + a[2] + a[3] + b[7]
"#;
    let dyn_src = r#"
def calc (a0 : Vec Int ?) (b : Vec Int ?) : Int :=
  let mut a := a0
  a[2] := 99
  a[0] + a[2] + a[3] + b[7]
def main : Int :=
  calc [10, 20, 30, 40] (fill 8 5)
"#;
    let module = lowered(folded_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "154");

    let folded_wasm = direct(folded_src);
    let dyn_wasm = direct(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded known-vec-elem wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&folded_wasm) {
        assert_eq!(out, "154");
    }
}

#[test]
fn wave61_prover_power_46_linear_and_or_join() {
    // 6-clause conjunction: before v5.61.0 this blew up to O(2^6) characters in Lean VC!
    let src = r#"
def bounded_div (a : Int) (b : Int) (c : Int) : Int
  requires a > 0 && a < 100 && b > 0 && b < 100 && c > 0 && c < 100 :=
  10000 / (a + b + c)

def main : Int := bounded_div 10 20 30
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "166");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_lean = goals.last().and_then(|g| g.lean.as_deref()).unwrap_or("");
    // Linear O(N) conjunction stays compact (< 900 chars instead of > 8,000 chars!)
    assert!(
        last_lean.len() < 900,
        "expected O(N) compact Lean VC (< 900 chars), got {} chars:\n{last_lean}",
        last_lean.len()
    );
    assert!(
        !last_lean.contains("\\/"),
        "pure && contract should not contain disjunctive blowup:\n{last_lean}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w61_vc_{}.ruchy", std::process::id()));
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
