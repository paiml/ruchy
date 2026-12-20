//! Wave 60 (v5.60.0 — Tricentennial 300-Flagship-Sim Milestone):
//! 1. 300-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known scalar field/payload folding (`Op::Get`, `Op::Payload`, `Op::SetField`).
//! 3. Prover Power 45.0 (`src/vc.rs`): canonical `0 - (-y)` double-negation cancellation and
//!    paren-balanced `(a + b) - b == a` / `(a - b) + b == a` cancellation in `vc::arith`.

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
fn wave60_flagship_300_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/bellman_ford_6node.ruchy",
        "examples/wasm/floyd_warshall_5node.ruchy",
        "examples/wasm/boruvka_mst_6node.ruchy",
        "examples/wasm/kruskal_dsu_6node.ruchy",
        "examples/wasm/kmp_prefix_match_12.ruchy",
        "examples/wasm/z_algo_pattern_12.ruchy",
        "examples/wasm/manacher_palin_11.ruchy",
        "examples/wasm/levenshtein_dp_6x6.ruchy",
        "examples/wasm/jacobi_3x3_solver.ruchy",
        "examples/wasm/gauss_seidel_3x3.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave60_sims_{}", std::process::id()));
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
fn wave60_direct_wasm_scalar_field_and_payload_folding() {
    let folded_src = r#"
type BoxVal := | Empty | Val Int Int
type Pair := { a : Int, b : Int }
def main : Int :=
  let p : Pair := { a := 10, b := 20 }
  let mut q := p
  q.b := 35
  let t := (3, 7)
  let v := Val 100 23
  let r := match v
    | Val x y => x + y
    | Empty => 0
  q.a + q.b + t.0 + t.1 + r
"#;
    let dyn_src = r#"
type BoxVal := | Empty | Val Int Int
type Pair := { a : Int, b : Int }
def calc (p : Pair) (t : (Int, Int)) (v : BoxVal) : Int :=
  let mut q := p
  q.b := 35
  let r := match v
    | Val x y => x + y
    | Empty => 0
  q.a + q.b + t.0 + t.1 + r
def main : Int :=
  let p : Pair := { a := 10, b := 20 }
  calc p (3, 7) (Val 100 23)
"#;
    let ast = ruchy::parse::parse(folded_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    let vm_out = ruchy::vm::run(&module).expect("vm");
    assert_eq!(vm_out.trim(), "178");

    let folded_wasm = emit_direct_src(folded_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded scalar field/payload wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w60_fold_{}.wasm", std::process::id()));
        std::fs::write(&wp, &folded_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "178");
    }
}

#[test]
fn wave60_prover_power_45_add_sub_cancellation_and_double_neg() {
    let src = r#"
def safe_cancel (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let a := (x + k) - k
  let b := (x - k) + k
  let c := 0 - (0 - x)
  let d := a + b + c
  10000 / d

def main : Int := safe_cancel 10 7
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "333");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(v0 * (3 : Int))") || last_states.contains("((v0 + v0) + v0)"),
        "expected (x+k)-k, (x-k)+k, and 0-(0-x) all to simplify to v0 in final div goal, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w60_vc_{}.ruchy", std::process::id()));
        std::fs::write(&tmp, src).expect("write");
        let out = Command::new(bin())
            .env("RUCHY_LEAN", &lean)
            .args(["prove", tmp.to_str().unwrap()])
            .output()
            .expect("prove");
        let _ = std::fs::remove_file(&tmp);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "prove failed: stdout={stdout} stderr={}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !stdout.contains("unproven") && !stdout.contains("0 proven"),
            "expected all obligations proven, got:\n{stdout}"
        );
    }
}
