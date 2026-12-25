//! Wave 67 (v5.67.0 — 370-Flagship-Sim Milestone):
//! 1. 370-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM bit-exact `Op::SetField` no-op elision when writing the same constant bit
//!    pattern already stored at field `idx`.
//! 3. Prover Power 52.0 (`src/vc.rs`): exact `(q * k) / k == q` and `(q * k) % k == 0`
//!    (and `(k * q)`) cancellation in `vc::divided`.

use crate::four::{bin, direct, in_wasmtime, lowered};
use std::process::Command;

#[test]
fn wave67_direct_wasm_noop_setfield_elision() {
    let opt_src = r#"
type Pair := { a : Int, b : Int }
def calc (x : Int) : Int :=
  let mut p : Pair := { a := 10, b := 32 }
  p.a := 10
  p.b := 32
  p.a + p.b + x
def main : Int := calc 0
"#;
    let dyn_src = r#"
type Pair := { a : Int, b : Int }
def calc (x : Int) (y : Int) (z : Int) : Int :=
  let mut p : Pair := { a := 10, b := 32 }
  p.a := y
  p.b := z
  p.a + p.b + x
def main : Int := calc 0 10 32
"#;
    let module = lowered(opt_src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = direct(opt_src);
    let dyn_wasm = direct(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected noop SetField elided wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Some(out) = in_wasmtime(&opt_wasm) {
        assert_eq!(out, "42");
    }
}

#[test]
fn wave67_prover_power_52_mul_div_rem_cancellation() {
    let src = r#"
def safe_scale (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let p := x * 7
  let q := p / 7
  let r := p % 7
  1000 / (q + r)

def main : Int := safe_scale 10
"#;
    let module = lowered(src);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w67_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 52.0 should cancel (x * 7) / 7 == x and (x * 7) % 7 == 0:\n{stdout}"
        );
    }
}
