//! Wave 48+49+50 (v5.28.0) 75-Flagship-Sim 30x mega-milestone test suite:
//! - Direct WASM 23.0: `fill(n, vec)` marks prototype Vec as shared so mutating one row triggers COW
//! - Prover Power 22.0: Recursive `join_val` across nested `Val::Fields` and `Val::Variant` (Lean 4.15.0 `--strict`)
//! - 75-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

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
fn wave28_direct_wasm_fill_nested_vec_cow_isolation() {
    let src = "\
def main : Int :=
  let proto := [1, 2, 3]
  let mut mat := fill 3 proto
  let mut row0 := mat[0]
  row0[1] := 99
  mat[0] := row0
  -- mat[1][1] and proto[1] MUST remain 2 (COW isolation), while mat[0][1] == 99!
  mat[0][1] * 100 + mat[1][1] * 10 + proto[1]
";
    let dir = std::env::temp_dir().join("ruchy_wave28_fill_cow");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("fill_cow.ruchy");
    std::fs::write(&path, src).unwrap();

    let vm = run_engine(&path, "vm");
    let jit = run_engine(&path, "jit");
    assert_eq!(vm, "9922");
    assert_eq!(jit, "9922");

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let parsed = ruchy::parse::parse(src).expect("parse");
        let checked = ruchy::check::check(&parsed).expect("check");
        let module = ruchy::lower::lower(&checked);
        let bytes = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
        let wasm_path = dir.join("fill_cow.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();
        let run = Command::new(wasmtime)
            .args(["--invoke", "main", wasm_path.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(run.status.success());
        let got = String::from_utf8(run.stdout).unwrap().trim().to_string();
        assert_eq!(
            got, "9922",
            "Direct WASM fill(n, vec) COW isolation failed!"
        );
    }
}

#[test]
fn wave28_prover_recursive_nested_fields_in_variant_branch_join() {
    let src = "\
type Inner := { idx : Nat, xs : Vec Int 3 }
type Wrap := | Boxed Inner | EmptyWrap

def read_joined (flag : Bool) : Int :=
  let w : Wrap := if flag then
    Boxed { idx := 1, xs := [10, 20, 30] }
  else
    Boxed { idx := 2, xs := [40, 50, 60] }
  match w
  | Boxed inner => inner.xs[inner.idx]
  | EmptyWrap => 0

def main : Int := read_joined true
";
    let parsed = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&parsed).expect("check");
    let module = ruchy::lower::lower(&checked);
    let f = module
        .fns
        .iter()
        .find(|f| f.name == "read_joined")
        .expect("read_joined");
    let goals = ruchy::vc::goals(f);
    let idx_goals: Vec<_> = goals
        .iter()
        .filter(|g| matches!(g.kind, ruchy::oblige::Kind::Index))
        .collect();
    assert_eq!(idx_goals.len(), 1);
    assert!(
        idx_goals[0].lean.is_some(),
        "Prover Power 22.0 recursive join_val failed to preserve nested Fields inside Variant!"
    );

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let dir = std::env::temp_dir().join("ruchy_wave28_vc");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("nested_join.ruchy");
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
            "Prover Power 22.0 --strict failed on nested Variant(Fields) branch join!\nstdout: {stdout}\nstderr: {stderr}"
        );
    }
}

#[test]
fn wave28_five_new_flagship_sims_four_way_bit_exact() {
    let sims = [
        ("examples/wasm/fft_radix2_8pt.ruchy", true),
        ("examples/wasm/lu_decomp_3x3.ruchy", true),
        ("examples/wasm/secant_root.ruchy", true),
        ("examples/wasm/kmeans_2d_3cluster.ruchy", true),
        ("examples/wasm/toposort_dag_6node.ruchy", false),
    ];
    let dir = std::env::temp_dir().join("ruchy_wave28_sims");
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
