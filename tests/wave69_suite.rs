//! Wave 69 (v5.69.0 — 390-Flagship-Sim Milestone):
//! 1. 390-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM zero-length `zeros 0` / `fill 0 v` fast-path (`src/wasm/emit.rs`), emitting
//!    a bare 8-byte header allocation with zero fill loop.
//! 3. Prover Power 54.0 (`src/vc.rs`): chained constant-offset combining `(x +/- c1) +/- c2`
//!    in `vc::arith`, collapsing multi-step index shifts `(i + 1) + 1 - 2 -> i`.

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
fn wave69_flagship_390_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/rc_lowpass_step.ruchy",
        "examples/wasm/rlc_damped_circuit.ruchy",
        "examples/wasm/wheatstone_bridge.ruchy",
        "examples/wasm/coulomb_3charge_2d.ruchy",
        "examples/wasm/lorentz_boris_2d.ruchy",
        "examples/wasm/blackbody_planck.ruchy",
        "examples/wasm/carnot_otto_cycle.ruchy",
        "examples/wasm/newton_cooling_cup.ruchy",
        "examples/wasm/doppler_radar_shift.ruchy",
        "examples/wasm/standing_wave_modes.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave69_sims_{}", std::process::id()));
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
fn wave69_direct_wasm_zero_len_zeros_fill_fast_path() {
    let opt_src = r#"
def main : Nat :=
  let a := zeros 0
  let b := fill 0 42
  a.len + b.len
"#;
    let dyn_src = r#"
def mk (n : Nat) : Nat :=
  let a := zeros n
  let b := fill n 42
  a.len + b.len
def main : Nat := mk 0
"#;
    let ast = ruchy::parse::parse(opt_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "0");

    let opt_wasm = emit_direct_src(opt_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected zero-len zeros/fill wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w69_z0_{}.wasm", std::process::id()));
        std::fs::write(&wp, &opt_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "0");
    }
}

#[test]
fn wave69_prover_power_54_chained_const_offset_combining() {
    let src = r#"
def safe_chain (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let a := x + 3
  let b := a + 4
  let c := b - 7
  1000 / c

def main : Int := safe_chain 10
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "expected ((x + 3) + 4) - 7 to collapse to v0 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w69_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 54.0 should prove all obligations:\n{stdout}"
        );
    }
}
