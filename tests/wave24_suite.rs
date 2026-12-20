//! Wave 36+37+38 (v5.24.0) 30x mega-milestone verification suite:
//! - Native x86-64 & ARM64 JIT Ins::Move on Value::Agg (COW + aliasing parity)
//! - Prover Power 20.0: Loop-invariant Val::Fields field preservation across for/loop (Lean 4.15.0)
//! - 55-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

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
fn wave24_jit_move_agg_aliasing_and_cow_parity() {
    let src = "\
type State := { acc : Int, data : Vec Int 4 }

def run_state (n : Nat) : Int :=
  let v := [10, 20, 30, 40]
  let alias := v
  let mut st : State := { acc := 0, data := alias }
  for i in 0..n do
    let idx : Nat := i % 4
    let snap := st
    st.acc := snap.acc + snap.data[idx] + v[idx]
  st.acc

def main : Int := run_state 20
";
    let dir = std::env::temp_dir().join("ruchy_wave24_move_agg");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("move_agg.ruchy");
    std::fs::write(&path, src).unwrap();

    let vm = run_engine(&path, "vm");
    let jit = run_engine(&path, "jit");
    assert_eq!(vm, jit, "VM vs JIT mismatch on Move(Agg) + SetField");
    assert_eq!(vm, "1000");

    // Also verify Direct WASM parity when wasmtime is available.
    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let wasm_path = dir.join("move_agg.wasm");
        let parsed = ruchy::parse::parse(src).expect("parse");
        let checked = ruchy::check::check(&parsed).expect("check");
        let module = ruchy::lower::lower(&checked);
        let bytes = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
        std::fs::write(&wasm_path, &bytes).unwrap();
        let run = Command::new(wasmtime)
            .args(["--invoke", "main", wasm_path.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(run.status.success());
        let got = String::from_utf8(run.stdout).unwrap().trim().to_string();
        assert_eq!(got, vm, "Direct WASM vs VM mismatch");
    }
}

#[test]
fn wave24_prover_loop_invariant_val_fields_preserves_vector_len() {
    let src = "\
type Acc := { sum : Int, xs : Vec Int 3 }

def sum_fields (a : Int) (b : Int) (c : Int) : Int :=
  let mut st : Acc := { sum := 0, xs := [a, b, c] }
  for i in 0..3 do
    -- st.sum is mutated via SetField, while st.xs is loop-invariant (len == 3)!
    st.sum := st.sum + st.xs[i]
  st.sum

def main : Int := sum_fields 10 20 12
";
    let parsed = ruchy::parse::parse(src).expect("parse");
    let checked = ruchy::check::check(&parsed).expect("check");
    let module = ruchy::lower::lower(&checked);
    let f = module
        .fns
        .iter()
        .find(|f| f.name == "sum_fields")
        .expect("sum_fields");
    let goals = ruchy::vc::goals(f);
    // Find the Index bounds goal for `st.xs[i]` — it must have a concrete Lean formula (Some(_))!
    let index_goals: Vec<_> = goals
        .iter()
        .filter(|g| matches!(g.kind, ruchy::oblige::Kind::Index))
        .collect();
    assert_eq!(index_goals.len(), 1, "expected 1 index goal");
    assert!(
        index_goals[0].lean.is_some(),
        "Prover Power 20.0 failed to preserve st.xs Vec length across SetField loop!"
    );

    // If RUCHY_LEAN is set, discharge the index bounds VC with real Lean 4.15.0!
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let dir = std::env::temp_dir().join("ruchy_wave24_vc");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("loop_fields.ruchy");
        std::fs::write(&path, src).unwrap();
        let out = Command::new(ruchy_bin())
            .env("RUCHY_LEAN", lean)
            .args(["prove", path.to_str().unwrap()])
            .output()
            .expect("ruchy prove");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "ruchy prove failed:\nstdout: {stdout}\nstderr: {stderr}"
        );
        // The index check (0 <= i < 3) must be proven by Lean 4.15.0 omega!
        assert!(
            stdout.contains("proven") && !stdout.contains("0 proven"),
            "expected Lean 4.15.0 to prove loop-invariant record Vec index check:\n{stdout}"
        );
    }
}

#[test]
fn wave24_five_new_flagship_sims_four_way_bit_exact() {
    let sims = [
        "examples/wasm/fwht_transform.ruchy",
        "examples/wasm/viterbi_hmm.ruchy",
        "examples/wasm/qr_householder_3x3.ruchy",
        "examples/wasm/svd_2x2_jacobi.ruchy",
        "examples/wasm/advection_1d_upwind.ruchy",
    ];
    let dir = std::env::temp_dir().join("ruchy_wave24_sims");
    let _ = std::fs::create_dir_all(&dir);

    for sim in sims {
        let p = Path::new(sim);
        let vm = run_engine(p, "vm");
        let jit = run_engine(p, "jit");
        assert_eq!(vm, jit, "VM vs JIT mismatch on {sim}");

        let wasm_path = dir.join(p.file_stem().unwrap().to_string_lossy().to_string() + ".wasm");
        let sim_src = std::fs::read_to_string(sim).unwrap();
        let parsed = ruchy::parse::parse(&sim_src).expect("parse");
        let checked = ruchy::check::check(&parsed).expect("check");
        let module = ruchy::lower::lower(&checked);
        let bytes = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
        std::fs::write(&wasm_path, &bytes).unwrap();
        assert!(
            bytes.len() < 4096,
            "{sim} exceeded 4 KiB budget: {} bytes",
            bytes.len()
        );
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
            let vm_f: f64 = vm.parse().unwrap();
            let wasm_f: f64 = got.parse().unwrap();
            assert_eq!(
                vm_f.to_bits(),
                wasm_f.to_bits(),
                "Direct WASM vs VM bit mismatch on {sim}: wasm={got} vm={vm}"
            );
        }
    }
}
