//! Wave 63 (v5.63.0 — 330-Flagship-Sim Milestone):
//! 1. 330-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-length `Vec` structural `==`/`!=` constant folding (`fold_vec_eq`)
//!    and `Op::Loop`/`Op::For` dead-continue elision (`if exited.is_none()`).
//! 3. Prover Power 48.0 (`src/vc.rs`): known-different-length `Val::Vector` `==`/`!=` folding
//!    in `vc::compared` so unreachable branches guarded by mismatched vector lengths prove vacuously.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave63_direct_wasm_known_vec_eq_and_dead_branch_folding() {
    let folded_src = r#"
def main : Int :=
  let a : Vec Int ? := [1, 2, 3]
  let b : Vec Int ? := [1, 2, 3]
  let c : Vec Int ? := [1, 2]
  let x := if a == b then 40 else 999
  let y := if a == c then 888 else 2
  x + y
"#;
    let dyn_src = r#"
def cmp (a : Vec Int ?) (b : Vec Int ?) (c : Vec Int ?) : Int :=
  let x := if a == b then 40 else 999
  let y := if a == c then 888 else 2
  x + y
def main : Int :=
  cmp [1, 2, 3] [1, 2, 3] [1, 2]
"#;
    let module = lowered(folded_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let folded_wasm = direct(folded_src);
    let dyn_wasm = direct(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded vec-eq wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&folded_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave63_prover_power_48_mismatched_vec_len_eq_vacuous() {
    let src = r#"
def safe_mismatch (x : Int) : Int :=
  let a : Vec Int ? := [x, 1]
  let b : Vec Int ? := [x, 1, 2]
  if a == b then
    100 / 0
  else
    42

def main : Int := safe_mismatch 7
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w63_vc_{}.ruchy", std::process::id()));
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
            "expected unreachable div-by-zero under mismatched vec-len == to prove vacuously:\n{stdout}"
        );
    }
}
