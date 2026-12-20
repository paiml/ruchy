//! Wave 75 (v5.75.0 — 450-Flagship-Sim + Prover Power 60.0 Diamond Milestone):
//! 1. 450-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (441..=450, 4-way parity).
//! 2. Direct WASM symmetric `Int` left-operand boundary comparison folding (`i64::MIN <= y`,
//!    `i64::MAX >= y`, `i64::MIN > y`, `i64::MAX < y`).
//! 3. Prover Power 60.0 (`src/vc.rs`): tautological type-range boundary comparisons in
//!    `vc::compared`, folding `n < 0 -> False` and `n >= 0 -> True` on `Nat` directly so
//!    `vc::join_val` preserves exact symbolic state across dead branches.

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
fn wave75_flagship_450_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/haversine_geodesic.ruchy",
        "examples/wasm/truss_3bar_fem.ruchy",
        "examples/wasm/cantilever_beam_ei.ruchy",
        "examples/wasm/mohr_circle_stress.ruchy",
        "examples/wasm/thermal_stress_bar.ruchy",
        "examples/wasm/spring_mass_3dof.ruchy",
        "examples/wasm/seismic_ricker_1d.ruchy",
        "examples/wasm/karplus_strong_16.ruchy",
        "examples/wasm/schroeder_reverb_16.ruchy",
        "examples/wasm/helmholtz_resonator.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave75_sims_{}", std::process::id()));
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
fn wave75_direct_wasm_symmetric_int_boundary_cmp_folding() {
    let opt_src = r#"
def calc (x : Int) : Int :=
  let hi : Int := 9223372036854775807
  let a := if hi >= x then 40 else 999
  let b := if hi < x then 888 else 2
  a + b
def main : Int := calc 17
"#;
    let dyn_src = r#"
def calc (x : Int) (hi : Int) : Int :=
  let a := if hi >= x then 40 else 999
  let b := if hi < x then 888 else 2
  a + b
def main : Int := calc 17 9223372036854775807
"#;
    let ast = ruchy::parse::parse(opt_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = emit_direct_src(opt_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected symmetric Int boundary folded wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w75_ib_{}.wasm", std::process::id()));
        std::fs::write(&wp, &opt_wasm).expect("write wasm");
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
fn wave75_prover_power_60_tautological_range_cmp_preserves_exact_state() {
    let src = r#"
def safe_nat_taut (n : Nat) : Int :=
  let mut d := 5
  if n < 0 then
    d := 0
  100 / d

def main : Int := safe_nat_taut 7
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "20");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not ((5 : Int) = (0 : Int)))"),
        "Prover Power 60.0 should preserve exact d == 5 across dead Nat < 0 branch, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w75_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 60.0 should prove all obligations:\n{stdout}"
        );
    }
}
