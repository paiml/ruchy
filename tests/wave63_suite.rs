//! Wave 63 (v5.63.0 — 330-Flagship-Sim Milestone):
//! 1. 330-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-length `Vec` structural `==`/`!=` constant folding (`fold_vec_eq`)
//!    and `Op::Loop`/`Op::For` dead-continue elision (`if exited.is_none()`).
//! 3. Prover Power 48.0 (`src/vc.rs`): known-different-length `Val::Vector` `==`/`!=` folding
//!    in `vc::compared` so unreachable branches guarded by mismatched vector lengths prove vacuously.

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
fn wave63_flagship_330_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/poisson_sor_4x4.ruchy",
        "examples/wasm/biharmonic_beam_1d.ruchy",
        "examples/wasm/diffusion_reaction_1d.ruchy",
        "examples/wasm/lotka_volterra_rk2.ruchy",
        "examples/wasm/sir_epidemic_rk2.ruchy",
        "examples/wasm/duffing_oscillator.ruchy",
        "examples/wasm/van_der_pol_rk2.ruchy",
        "examples/wasm/lorenz_attractor_rk2.ruchy",
        "examples/wasm/rossler_chaos_rk2.ruchy",
        "examples/wasm/pendulum_cart_rk2.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave63_sims_{}", std::process::id()));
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
    let ast = ruchy::parse::parse(folded_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let folded_wasm = emit_direct_src(folded_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded vec-eq wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w63_veq_{}.wasm", std::process::id()));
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
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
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
