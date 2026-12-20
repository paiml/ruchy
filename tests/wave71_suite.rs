//! Wave 71 (v5.71.0 — 410-Flagship-Sim Milestone + `src/wasm/prim_ops.rs` Modularization):
//! 1. 410-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (401..=410, 4-way parity).
//! 2. Extracted `src/wasm/prim_ops.rs` (~308 LOC) from `src/wasm/emit.rs` (shrinking `emit.rs`
//!    to 1,676 LOC, well below the 2,000 LOC cap) + unrolled `zeros 2` loop-free fast-path.
//! 3. Prover Power 56.0 (`src/vc.rs`): `x - (x - y) == y`, `x - (x + y) == -y`, and
//!    `x - (y + x) == -y` cancellation in `vc::arith`.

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
fn wave71_flagship_410_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/dna_gc_content_16.ruchy",
        "examples/wasm/dna_revcomp_match.ruchy",
        "examples/wasm/needleman_wunsch_6.ruchy",
        "examples/wasm/smith_waterman_6.ruchy",
        "examples/wasm/hardy_weinberg_gen.ruchy",
        "examples/wasm/michaelis_menten.ruchy",
        "examples/wasm/arrhenius_kinetics.ruchy",
        "examples/wasm/ph_titration_curve.ruchy",
        "examples/wasm/logistic_harvest.ruchy",
        "examples/wasm/leslie_age_matrix.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave71_sims_{}", std::process::id()));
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
fn wave71_direct_wasm_unrolled_zeros_2_fast_path() {
    let opt_src = r#"
def main : f64 :=
  let mut a := zeros 2
  a[0] := 1.5
  a[0] + a[1]
"#;
    let dyn_src = r#"
def mk (n : Nat) : f64 :=
  let mut a := zeros n
  a[0] := 1.5
  a[0] + a[1]
def main : f64 := mk 2
"#;
    let ast = ruchy::parse::parse(opt_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "1.5");

    let opt_wasm = emit_direct_src(opt_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected unrolled zeros 2 wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w71_z2_{}.wasm", std::process::id()));
        std::fs::write(&wp, &opt_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "1.5");
    }
}

#[test]
fn wave71_prover_power_56_sub_nested_sub_add_cancellation() {
    let src = r#"
def safe_rem_diff (n : Int) (k : Int) : Int
  requires n > 0 && n < 1000 && k > 0 && k < 1000 :=
  let rem := n - k
  let used := n - rem
  1000 / used

def main : Int := safe_rem_diff 50 10
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v1 = (0 : Int)))"),
        "expected n - (n - k) to collapse to v1 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w71_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 56.0 should prove all obligations:\n{stdout}"
        );
    }
}
