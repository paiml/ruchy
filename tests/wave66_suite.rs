//! Wave 66 (v5.66.0 — 360-Flagship-Sim Milestone):
//! 1. 360-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM symbolic `lo == hi` zero-trip `Op::For` elision + bit-exact `Op::SetIndex`
//!    no-op elision when writing the same constant bit pattern already stored at `a[i]`.
//! 3. Prover Power 51.0 (`src/vc.rs`): symbolic zero-trip `Op::For` (`l.text == h.text`) in
//!    `vc::counted`, preserving exact pre-loop state & facts for any symbolic `n`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave66_direct_wasm_symbolic_zero_trip_for_and_noop_setindex() {
    let opt_src = r#"
def calc (n : Int) : Int :=
  let mut v := fill 8 5
  v[2] := 5
  v[4] := 5
  for _i in n..n do
    v[0] := 99
  v[2] + v[4] + n
def main : Int := calc 32
"#;
    let dyn_src = r#"
def calc (n : Int) (m : Int) (x : Int) : Int :=
  let mut v := fill 8 5
  v[2] := x
  v[4] := x
  for _i in n..m do
    v[0] := 99
  v[2] + v[4] + n
def main : Int := calc 32 32 5
"#;
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected elided symbolic zero-trip + noop SetIndex wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave66_prover_power_51_symbolic_zero_trip_for() {
    let src = r#"
def safe_sym_zero (n : Int) : Int :=
  let mut d := 5
  for _i in n..n do
    d := 0
  100 / d

def main : Int := safe_sym_zero 17
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "20");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w66_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 51.0 should preserve d == 5 across symbolic zero-trip n..n:\n{stdout}"
        );
    }
}
