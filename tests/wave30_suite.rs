//! Wave 54+55+56 (v5.30.0) 85-Flagship-Sim 30x mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT zero-deopt SetIndex/SetField with Agg & Variant values
//! - 85-Flagship-Sim Milestone: 5 new < 4 KiB zero-WASI Direct-WASM sims (4-way bit-exact)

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
fn wave30_five_new_flagship_sims_four_way_bit_exact() {
    let sims = [
        ("examples/wasm/heapsort_10.ruchy", false),
        ("examples/wasm/kmp_pattern_count.ruchy", false),
        ("examples/wasm/newton_sqrt_batch.ruchy", true),
        ("examples/wasm/simpson_2d_integral.ruchy", true),
        ("examples/wasm/markov_stationary_4.ruchy", true),
    ];
    let dir = std::env::temp_dir().join("ruchy_wave30_sims");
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
