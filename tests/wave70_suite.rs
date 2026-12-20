//! Wave 70 (v5.70.0 — QUADRICENTENNIAL 400-FLAGSHIP-SIM MILESTONE):
//! 1. 400-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (391..=400, 4-way parity).
//! 2. Direct WASM single-element `zeros 1` / `fill 1 v` unrolled allocation fast-path (`src/wasm/emit.rs`),
//!    skipping loop control flow entirely.
//! 3. Prover Power 55.0 (`src/vc.rs`): chained constant-multiplier combining `(x * c1) * c2 -> x * (c1 * c2)`
//!    in `vc::arith`, composing with Prover Power 52.0 so `((x * 2) * 3) / 6` collapses directly to `x`.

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
fn wave70_flagship_400_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/schrodinger_1d_split.ruchy",
        "examples/wasm/harmonic_osc_qm.ruchy",
        "examples/wasm/lorentz_gamma_boost.ruchy",
        "examples/wasm/schwarzschild_orbit.ruchy",
        "examples/wasm/lane_emden_polytrope.ruchy",
        "examples/wasm/logistic_sgd_1d.ruchy",
        "examples/wasm/linear_ridge_gd.ruchy",
        "examples/wasm/perceptron_2d_train.ruchy",
        "examples/wasm/kmeans_1d_3clust.ruchy",
        "examples/wasm/softmax_cross_ent.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave70_sims_{}", std::process::id()));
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
fn wave70_direct_wasm_single_elem_zeros_fill_fast_path() {
    let opt_src = r#"
def main : Int :=
  let a := zeros 1
  let b := fill 1 42
  b[0] + (if a[0] == 0.0 then 0 else 1)
"#;
    let dyn_src = r#"
def mk (n : Nat) : Int :=
  let a := zeros n
  let b := fill n 42
  b[0] + (if a[0] == 0.0 then 0 else 1)
def main : Int := mk 1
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
        "expected unrolled 1-elem zeros/fill wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w70_z1_{}.wasm", std::process::id()));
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
fn wave70_prover_power_55_chained_const_mul_combining() {
    let src = r#"
def safe_mul_chain (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let a := x * 2
  let b := a * 3
  let c := b / 6
  1000 / c

def main : Int := safe_mul_chain 10
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "expected ((x * 2) * 3) / 6 to collapse to v0 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w70_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 55.0 should prove all obligations:\n{stdout}"
        );
    }
}
