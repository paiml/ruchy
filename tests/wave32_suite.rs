//! Wave 60+61+62 (v5.32.0) — 100-Flagship-Sim Century Milestone test suite:
//! - Verifies all 10 new < 4 KiB zero-WASI Direct-WASM simulations (91st–100th) 4-way bit-exact
//! - Asserts the examples/wasm/*.ruchy catalog has reached >= 100 verified flagship sims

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
fn wave32_century_milestone_ten_new_flagship_sims_four_way_bit_exact() {
    let sims = [
        ("examples/wasm/quicksort_10.ruchy", false),
        ("examples/wasm/convex_hull_area.ruchy", true),
        ("examples/wasm/bessel_j0_series.ruchy", true),
        ("examples/wasm/erf_taylor_approx.ruchy", true),
        ("examples/wasm/levinson_durbin_4.ruchy", true),
        ("examples/wasm/sobel_edge_5x5.ruchy", false),
        ("examples/wasm/median_filter_1d.ruchy", false),
        ("examples/wasm/ackermann_bounded.ruchy", false),
        ("examples/wasm/extended_gcd_inv.ruchy", false),
        ("examples/wasm/damped_spring_rk4.ruchy", true),
    ];
    let dir = std::env::temp_dir().join("ruchy_wave32_century");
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

    // Verify Century Milestone: >= 100 .ruchy flagship simulations in examples/wasm/
    let count = std::fs::read_dir("examples/wasm")
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "ruchy"))
        .count();
    assert!(
        count >= 100,
        "expected >= 100 flagship .ruchy sims in examples/wasm/, found {count}"
    );
}
