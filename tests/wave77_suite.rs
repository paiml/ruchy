//! Wave 77 (v5.77.0): 470-Flagship-Sim Milestone — Biophysics, Chem & Epidemiology
//! + Direct WASM `sum` f32 Constant Folding & Loop-Free `sum(1..=4)` Unrolling
//! + Prover Power 62.0 (`combine_like_terms` linear combination folding).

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

const SIMS: &[&str] = &[
    "michaelis_menten_ode",
    "hill_binding_curve",
    "lotka_volterra_2sp",
    "sis_endemic_ode",
    "seir_vaccine_wave",
    "fitzhugh_nagumo_spike",
    "hodgkin_huxley_gate",
    "moran_allele_drift",
    "chemostat_monod",
    "pharmacokinetic_2comp",
];

#[test]
fn wave77_ten_sims_vm_jit_wasm_parity_and_budget() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    for name in SIMS {
        let path = format!("examples/wasm/{name}.ruchy");
        let src = std::fs::read_to_string(&path).expect(&path);
        let vm = Command::new(bin())
            .args(["run", "--engine", "vm", &path])
            .output()
            .expect("vm");
        assert!(vm.status.success(), "{name} vm failed: {:?}", vm);
        let vm_out = String::from_utf8_lossy(&vm.stdout).trim().to_string();

        let jit = Command::new(bin())
            .args(["run", "--engine", "jit", &path])
            .output()
            .expect("jit");
        assert!(jit.status.success(), "{name} jit failed: {:?}", jit);
        let jit_out = String::from_utf8_lossy(&jit.stdout).trim().to_string();
        assert_eq!(vm_out, jit_out, "{name} VM != JIT");

        let bytes = emit_direct_src(&src);
        assert!(
            bytes.len() < 4096,
            "{name} wasm {} bytes >= 4096",
            bytes.len()
        );
        assert!(
            !bytes.windows(4).any(|w| w == b"wasi"),
            "{name} imported WASI"
        );

        if let Some(wt) = &wasmtime {
            let tmp =
                std::env::temp_dir().join(format!("ruchy_w77_{name}_{}.wasm", std::process::id()));
            std::fs::write(&tmp, &bytes).unwrap();
            let out = Command::new(wt)
                .args(["run", "--invoke", "main", tmp.to_str().unwrap()])
                .output()
                .expect("wasmtime");
            let _ = std::fs::remove_file(&tmp);
            assert!(out.status.success(), "{name} wasmtime failed: {:?}", out);
            let w_out = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert_eq!(vm_out, w_out, "{name} VM != Direct WASM");
        }
    }
}

#[test]
fn direct_wasm_sum_unrolled_small_vec_parity() {
    let src = r#"
def tri_sum (a : f64) (b : f64) (c : f64) : f64 :=
  let xs : Vec f64 3 := [a, b, c]
  sum xs

def main : f64 := tri_sum 1.25 2.5 3.75
"#;
    let bytes = emit_direct_src(src);
    assert!(
        bytes.len() < 700,
        "expected loop-free unrolled sum(3) wasm, got {}",
        bytes.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w77_sum3_{}.wasm", std::process::id()));
        std::fs::write(&tmp, &bytes).unwrap();
        let out = Command::new(&wt)
            .args(["run", "--invoke", "main", tmp.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&tmp);
        assert!(out.status.success(), "wasmtime failed: {:?}", out);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "7.5");
    }
}

#[test]
fn prover_power_62_combine_like_terms_linear_folding() {
    let src = r#"
def safe_linear (x : Int) : Int requires x >= 1 && x <= 100 :=
  let a : Int := x * 3
  let b : Int := x * 2
  let d : Int := a - b
  1000 / d

def main : Int := safe_linear 25
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "40");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(Not (v0 = (0 : Int)))"),
        "Prover Power 62.0 should fold (x * 3) - (x * 2) -> x, got:
{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w77_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 62.0 should prove all obligations:
{stdout}"
        );
    }
}
