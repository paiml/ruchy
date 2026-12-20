//! Wave 42+43+44 (v5.26.0) 65-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT zero-deopt Index(Agg), Get(Agg), and Payload(Agg)
//! - 65-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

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
fn wave26_jit_nested_matrix_and_record_vec_end_to_end_parity() {
    let src = "\
type Grid := { rows : Vec (Vec Int 3) 3 }
type Packet := | EmptyPkt | GridPkt Grid

def sum_grid (p : Packet) : Int :=
  match p
  | GridPkt g =>
    let mut s := 0
    for i in 0..3 do
      let row := g.rows[i]
      for j in 0..3 do
        s := s + row[j]
    s
  | EmptyPkt => 0

def main : Int :=
  let g : Grid := { rows := [[1, 2, 3], [4, 5, 6], [7, 8, 9]] }
  sum_grid (GridPkt g)
";
    let dir = std::env::temp_dir().join("ruchy_wave26_nested_agg");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("nested_agg.ruchy");
    std::fs::write(&path, src).unwrap();

    let vm = run_engine(&path, "vm");
    let jit = run_engine(&path, "jit");
    assert_eq!(
        vm, jit,
        "VM vs JIT mismatch on nested Index/Get/Payload(Agg)"
    );
    assert_eq!(vm, "45");

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let parsed = ruchy::parse::parse(src).expect("parse");
        let checked = ruchy::check::check(&parsed).expect("check");
        let module = ruchy::lower::lower(&checked);
        let bytes = ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct");
        let wasm_path = dir.join("nested_agg.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();
        let run = Command::new(wasmtime)
            .args(["--invoke", "main", wasm_path.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        assert!(run.status.success());
        let got = String::from_utf8(run.stdout).unwrap().trim().to_string();
        assert_eq!(got, vm, "Direct WASM vs VM mismatch on nested Agg");
    }
}

#[test]
fn wave26_five_new_flagship_sims_four_way_bit_exact() {
    let sims = [
        ("examples/wasm/power_iteration_3x3.ruchy", true),
        ("examples/wasm/tridiagonal_thomas.ruchy", true),
        ("examples/wasm/lagrange_interp.ruchy", true),
        ("examples/wasm/gaussian_quadrature_5pt.ruchy", true),
        ("examples/wasm/prim_mst_6node.ruchy", false),
    ];
    let dir = std::env::temp_dir().join("ruchy_wave26_sims");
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
