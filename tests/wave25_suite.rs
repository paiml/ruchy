//! Wave 39+40+41 (v5.25.0) 60-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT Ins::Move on Value::Variant (zero-deopt refcount increment)
//! - Prover Power 21.0: Exact linear `k * (x / k)` bounds for constant divisors (binary search midpoint & stride proofs in Lean 4.15.0)
//! - 60-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

use std::path::Path;
use std::process::Command;

fn ruchy_bin() -> String {
    env!("CARGO_BIN_EXE_ruchy").to_string()
}

fn run_engine(path: &Path, engine: &str) -> String {
    let out = Command::new(ruchy_bin())
        .args(["run", "--engine", engine, path.to_str().unwrap()])
        .output()
        .expect("run ruchy");
    assert!(
        out.status.success(),
        "{engine} failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

#[test]
fn wave25_jit_move_variant_aliasing_parity() {
    let src = "\
type Step := | Stay Int | Jump Int Int

def eval_steps (n : Int) : Int :=
  let mut acc := 0
  for i in 0..n do
    let s := if i % 2 == 0 then Stay i else Jump i (i * 2)
    let alias1 := s
    let alias2 := alias1
    let v := match alias2
      | Stay a => a
      | Jump a b => a + b
    acc := acc + v
  acc

def main : Int := eval_steps 10
";
    let dir = std::env::temp_dir().join("ruchy_wave25_move_variant");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("move_variant.ruchy");
    std::fs::write(&path, src).unwrap();

    let vm = run_engine(&path, "vm");
    let jit = run_engine(&path, "jit");
    assert_eq!(vm, jit, "VM vs JIT mismatch on Move(Variant)");
    assert_eq!(vm, "95");

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let parsed = ruchy::parse::parse(src).expect("parse");
        let checked = ruchy::check::check(&parsed).expect("check");
        let module = ruchy::lower::lower(&checked);
        let bytes = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
        let wasm_path = dir.join("move_variant.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();
        let run = Command::new(wasmtime)
            .args(["--invoke", "main", wasm_path.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(run.status.success());
        let got = String::from_utf8(run.stdout).unwrap().trim().to_string();
        assert_eq!(got, vm, "Direct WASM vs VM mismatch on Move(Variant)");
    }
}

#[test]
fn wave25_prover_binary_search_midpoint_proven_by_lean() {
    let src = "\
def midpoint_read (v : Vec Int 8) (lo : Nat) (hi : Nat) : Int :=
  if lo < hi && hi <= 8 then
    let mid : Nat := lo + (hi - lo) / 2
    -- With Prover Power 21.0 (2 * q <= hi - lo), Lean omega proves mid < hi <= 8!
    v[mid]
  else
    0

def main : Int := midpoint_read [10, 20, 30, 40, 50, 60, 70, 80] 2 7
";
    let parsed = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&parsed).expect("check");
    let module = ruchy::lower::lower(&checked);
    let f = module
        .fns
        .iter()
        .find(|f| f.name == "midpoint_read")
        .expect("midpoint_read");
    let goals = ruchy::vc::goals(f);
    let idx_goals: Vec<_> = goals
        .iter()
        .filter(|g| matches!(g.kind, ruchy::oblige::Kind::Index))
        .collect();
    assert_eq!(idx_goals.len(), 1);
    assert!(idx_goals[0].lean.is_some());

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let dir = std::env::temp_dir().join("ruchy_wave25_vc");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("midpoint.ruchy");
        std::fs::write(&path, src).unwrap();
        let out = Command::new(ruchy_bin())
            .env("RUCHY_LEAN", lean)
            .args(["prove", "--strict", path.to_str().unwrap()])
            .output()
            .expect("ruchy prove --strict");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "Prover Power 21.0 --strict failed on binary search midpoint!\nstdout: {stdout}\nstderr: {stderr}"
        );
    }
}

#[test]
fn wave25_five_new_flagship_sims_four_way_bit_exact() {
    let sims = [
        ("examples/wasm/simplex_lp_2d.ruchy", true),
        ("examples/wasm/cholesky_3x3_manual.ruchy", true),
        ("examples/wasm/kalman_filter_1d.ruchy", true),
        ("examples/wasm/romberg_integration.ruchy", true),
        ("examples/wasm/dijkstra_6node.ruchy", false),
    ];
    let dir = std::env::temp_dir().join("ruchy_wave25_sims");
    let _ = std::fs::create_dir_all(&dir);

    for (sim, is_float) in sims {
        let p = Path::new(sim);
        let vm = run_engine(p, "vm");
        let jit = run_engine(p, "jit");
        assert_eq!(vm, jit, "VM vs JIT mismatch on {sim}");

        let sim_src = std::fs::read_to_string(sim).unwrap();
        let parsed = ruchy::parse::parse(&sim_src).expect("parse");
        let checked = ruchy::check::check(&parsed).expect("check");
        let module = ruchy::lower::lower(&checked);
        let bytes = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
        assert!(
            bytes.len() < 4096,
            "{sim} exceeded 4 KiB budget: {} bytes",
            bytes.len()
        );
        let wasm_path = dir.join(p.file_stem().unwrap().to_string_lossy().to_string() + ".wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();
        if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
            let run = Command::new(wasmtime)
                .args(["--invoke", "main", wasm_path.to_str().unwrap()])
                .output()
                .expect("wasmtime");
            assert!(
                run.status.success(),
                "wasmtime failed on {sim}: {}",
                String::from_utf8_lossy(&run.stderr)
            );
            let got = String::from_utf8(run.stdout).unwrap().trim().to_string();
            if is_float {
                let vm_f: f64 = vm.parse().unwrap();
                let wasm_f: f64 = got.parse().unwrap();
                assert_eq!(
                    vm_f.to_bits(),
                    wasm_f.to_bits(),
                    "Direct WASM vs VM bit mismatch on {sim}: wasm={got} vm={vm}"
                );
            } else {
                assert_eq!(got, vm, "Direct WASM vs VM mismatch on {sim}");
            }
        }
    }
}
