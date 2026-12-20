//! Wave 74 (v5.74.0 — 440-Flagship-Sim Milestone + `src/vc_alg.rs` Modularization):
//! 1. 440-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (431..=440, 4-way parity).
//! 2. Direct WASM tautological `Nat`/`Fin` (`x >= 0`, `x < 0`, `0 <= x`, `0 > x`) & `Int`
//!    (`i64::MIN`/`i64::MAX`) boundary comparison folding with dead-branch elimination.
//! 3. Extracted `src/vc_alg.rs` (~195 LOC) from `src/vc.rs` (shrinking `vc.rs` to ~1,710 LOC) +
//!    Prover Power 59.0: exact `(q * k) / (-k) == -q` & `(q * k) % (-k) == 0` in `vc::divided`.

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
fn wave74_flagship_440_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/reynolds_pipe_flow.ruchy",
        "examples/wasm/bernoulli_venturi.ruchy",
        "examples/wasm/stokes_settling_vel.ruchy",
        "examples/wasm/shallow_water_1d.ruchy",
        "examples/wasm/manning_open_chan.ruchy",
        "examples/wasm/darcy_groundwater.ruchy",
        "examples/wasm/muskingum_flood.ruchy",
        "examples/wasm/kalman_battery_soc.ruchy",
        "examples/wasm/mppt_solar_pv.ruchy",
        "examples/wasm/dc_buck_converter.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave74_sims_{}", std::process::id()));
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
    let ast = ruchy::parse::parse(opt_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = emit_direct_src(opt_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected folded Nat boundary cmp wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w74_nb_{}.wasm", std::process::id()));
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
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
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
