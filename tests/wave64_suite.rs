//! Wave 64 (v5.64.0 — 340-Flagship-Sim Milestone):
//! 1. 340-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-tuple & mismatched-variant structural `==`/`!=` constant folding
//!    (`fold_tuple_eq` + variant tag mismatch in `ConstEnv::fold_cmp_bin`).
//! 3. Prover Power 49.0 (`src/vc.rs`): mismatched `Val::Variant(ta, _)` vs `Val::Variant(tb, _)`
//!    `==`/`!=` folding in `vc::compared` so unreachable branches prove vacuously under Lean.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave64_direct_wasm_known_tuple_and_variant_eq_folding() {
    let folded_src = r#"
type Tag := | A Int | B Int
def main : Int :=
  let t1 := (10, 20)
  let t2 := (10, 20)
  let v1 := A 5
  let v2 := B 5
  let x := if t1 == t2 then 40 else 999
  let y := if v1 == v2 then 888 else 2
  x + y
"#;
    let dyn_src = r#"
type Tag := | A Int | B Int
def cmp (t1 : (Int, Int)) (t2 : (Int, Int)) (v1 : Tag) (v2 : Tag) : Int :=
  let x := if t1 == t2 then 40 else 999
  let y := if v1 == v2 then 888 else 2
  x + y
def main : Int :=
  cmp (10, 20) (10, 20) (A 5) (B 5)
"#;
    let module = lowered(folded_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let folded_wasm = direct(folded_src);
    let dyn_wasm = direct(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded tuple+variant eq wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&folded_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave64_prover_power_49_mismatched_variant_eq_vacuous() {
    let src = r#"
type Res := | Good Int | Bad Int
def safe_var (x : Int) : Int :=
  let a := Good x
  let b := Bad x
  if a == b then
    100 / 0
  else
    42

def main : Int := safe_var 9
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w64_vc_{}.ruchy", std::process::id()));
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
            "expected unreachable div-by-zero under mismatched variant == to prove vacuously:\n{stdout}"
        );
    }
}
