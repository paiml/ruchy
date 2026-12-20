//! Wave 65 (v5.65.0 — 350-Flagship-Sim + Prover Power 50.0 Golden Jubilee Milestone):
//! 1. 350-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM partial-tuple & named-record/variant known-field mismatch folding (`fold_fields_mismatch`).
//! 3. Prover Power 50.0 (`src/vc.rs`): structural equality decomposition (`fields_eq_prop`) for
//!    `Val::Fields` (tuples & records) and same-tag `Val::Variant`, letting Lean 4.15.0 learn
//!    component equalities `x = 10 /\ y = 20` from `if (x, y) == (10, 20)`.

use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

fn emit_direct_src(src: &str) -> Vec<u8> {
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct")
}

#[test]
fn wave65_flagship_350_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/monte_carlo_pi_lcg.ruchy",
        "examples/wasm/box_muller_approx.ruchy",
        "examples/wasm/markov_chain_3state.ruchy",
        "examples/wasm/pagerank_4node.ruchy",
        "examples/wasm/hmm_forward_2state.ruchy",
        "examples/wasm/bayes_coin_grid.ruchy",
        "examples/wasm/kalman_alpha_beta.ruchy",
        "examples/wasm/ema_macd_signal.ruchy",
        "examples/wasm/black_scholes_crr.ruchy",
        "examples/wasm/kelly_bankroll_sim.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave65_sims_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    for path in sims {
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let wasm = emit_direct_src(&src);
        assert!(
            wasm.len() < 4096,
            "{path} wasm {} bytes >= 4096",
            wasm.len()
        );
        assert!(
            !wasm.windows(4).any(|w| w == b"wasi"),
            "{path} must have zero WASI imports"
        );
        let vm = Command::new(bin())
            .args(["run", "--engine", "vm", path])
            .output()
            .expect("vm");
        assert!(vm.status.success(), "vm failed on {path}: {:?}", vm);
        let jit = Command::new(bin())
            .args(["run", "--engine", "jit", path])
            .output()
            .expect("jit");
        assert!(jit.status.success(), "jit failed on {path}: {:?}", jit);
        assert_eq!(
            String::from_utf8_lossy(&jit.stdout),
            String::from_utf8_lossy(&vm.stdout),
            "JIT != VM on {path}"
        );
        if let Some(ref wt) = wasmtime {
            let wp = tmp.join(format!(
                "{}.wasm",
                Path::new(path).file_stem().unwrap().to_string_lossy()
            ));
            std::fs::write(&wp, &wasm).expect("write wasm");
            let out = Command::new(wt)
                .args(["--invoke", "main"])
                .arg(&wp)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "wasmtime failed on {path}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let vm_s = String::from_utf8_lossy(&vm.stdout).trim().to_string();
            let wt_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert_eq!(wt_s, vm_s, "WASM != VM on {path}");
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn wave65_direct_wasm_partial_tuple_and_record_mismatch_folding() {
    let folded_src = r#"
type Pt := { x : Int, y : Int }
def check_mismatch (d : Int) : Int :=
  let t1 := (1, d)
  let t2 := (2, d)
  let p1 : Pt := { x := 10, y := d }
  let p2 : Pt := { x := 20, y := d }
  let a := if t1 == t2 then 999 else 40
  let b := if p1 == p2 then 888 else 2
  a + b
def main : Int := check_mismatch 7
"#;
    let dyn_src = r#"
type Pt := { x : Int, y : Int }
def check_mismatch (t1 : (Int, Int)) (t2 : (Int, Int)) (p1 : Pt) (p2 : Pt) : Int :=
  let a := if t1 == t2 then 999 else 40
  let b := if p1 == p2 then 888 else 2
  a + b
def main : Int :=
  let p1 : Pt := { x := 10, y := 7 }
  let p2 : Pt := { x := 20, y := 7 }
  check_mismatch (1, 7) (2, 7) p1 p2
"#;
    let ast = ruchy::parse::parse(folded_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let folded_wasm = emit_direct_src(folded_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected partial-mismatch folded wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w65_mm_{}.wasm", std::process::id()));
        std::fs::write(&wp, &folded_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "42");
    }
}

#[test]
fn wave65_prover_power_50_structural_tuple_and_variant_eq_decomposition() {
    let src = r#"
type BoxI := | Wrap Int
def safe_struct_eq (x : Int) (y : Int) : Int :=
  let p := (x, y)
  let q := (10, 20)
  if p == q then
    let b1 := Wrap x
    let b2 := Wrap 10
    if b1 == b2 then
      1000 / (x + y)
    else
      0
  else
    1

def main : Int := safe_struct_eq 10 20
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "33");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w65_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 50.0 should prove 1000 / (x + y) via (x, y) == (10, 20):\n{stdout}"
        );
    }
}
