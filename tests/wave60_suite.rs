//! Wave 60 (v5.60.0 — Tricentennial 300-Flagship-Sim Milestone):
//! 1. 300-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known scalar field/payload folding (`Op::Get`, `Op::Payload`, `Op::SetField`).
//! 3. Prover Power 45.0 (`src/vc.rs`): canonical `0 - (-y)` double-negation cancellation and
//!    paren-balanced `(a + b) - b == a` / `(a - b) + b == a` cancellation in `vc::arith`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave60_direct_wasm_scalar_field_and_payload_folding() {
    let folded_src = r#"
type BoxVal := | Empty | Val Int Int
type Pair := { a : Int, b : Int }
def main : Int :=
  let p : Pair := { a := 10, b := 20 }
  let mut q := p
  q.b := 35
  let t := (3, 7)
  let v := Val 100 23
  let r := match v
    | Val x y => x + y
    | Empty => 0
  q.a + q.b + t.0 + t.1 + r
"#;
    let dyn_src = r#"
type BoxVal := | Empty | Val Int Int
type Pair := { a : Int, b : Int }
def calc (p : Pair) (t : (Int, Int)) (v : BoxVal) : Int :=
  let mut q := p
  q.b := 35
  let r := match v
    | Val x y => x + y
    | Empty => 0
  q.a + q.b + t.0 + t.1 + r
def main : Int :=
  let p : Pair := { a := 10, b := 20 }
  calc p (3, 7) (Val 100 23)
"#;
    let module = lowered(folded_src);
    let vm_out = ruchy::vm::run(&module).expect("vm");
    assert_eq!(vm_out.trim(), "178");

    let folded_wasm = direct(folded_src);
    let dyn_wasm = direct(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded scalar field/payload wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&folded_wasm) {
        assert_eq!(out, "178");
    }
}

#[test]
fn wave60_prover_power_45_add_sub_cancellation_and_double_neg() {
    let src = r#"
def safe_cancel (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let a := (x + k) - k
  let b := (x - k) + k
  let c := 0 - (0 - x)
  let d := a + b + c
  10000 / d

def main : Int := safe_cancel 10 7
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "333");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(v0 * (3 : Int))") || last_states.contains("((v0 + v0) + v0)"),
        "expected (x+k)-k, (x-k)+k, and 0-(0-x) all to simplify to v0 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w60_vc_{}.ruchy", std::process::id()));
        std::fs::write(&tmp, src).expect("write");
        let out = Command::new(bin())
            .env("RUCHY_LEAN", &lean)
            .args(["prove", tmp.to_str().unwrap()])
            .output()
            .expect("prove");
        let _ = std::fs::remove_file(&tmp);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "prove failed: stdout={stdout} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.contains(", 0 checked at run time\n"),
            "expected all obligations proven, got:\n{stdout}"
        );
    }
}
