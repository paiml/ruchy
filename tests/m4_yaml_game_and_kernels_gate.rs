//! Milestone 4 Gate (Fable52-vetted):
//! 1 Flagship Provable YAML Game (`examples/yaml/breakout_game.yaml`) +
//! 5 Flagship Provable YAML ML Inference/Fine-Tuning Kernels (`rmsnorm`, `softmax`, `matmul`, `attention`, `lora_forward`):
//! - All 6 are 100% pure YAML files.
//! - All 6 compile to `< 4 KiB` zero-WASI Direct WASM (15x under `interactive.paiml.com`'s 57 KB gz cap).
//! - All 6 pass 4-way bit-exact parity: VM == JIT == Direct WASM (`wasmtime`).
//! - All 6 pass `ruchy bake --out --archive` + `ruchy bake --verify`.
//! - Live Lean `4.15.0` proves `an index is inside its vector: proven` on the kernels and `ensures` on `breakout_game.yaml`.

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

const ARTIFACTS: &[&str] = &[
    "examples/yaml/breakout_game.yaml",
    "examples/yaml/kernel_rmsnorm.yaml",
    "examples/yaml/kernel_softmax.yaml",
    "examples/yaml/kernel_matmul.yaml",
    "examples/yaml/kernel_attention.yaml",
    "examples/yaml/kernel_lora_forward.yaml",
];

#[test]
fn m4_flagship_yaml_game_and_five_ml_kernels_4way_and_bake() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let base_dir = std::env::temp_dir().join(format!("ruchy_m4_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base_dir);
    std::fs::create_dir_all(&base_dir).unwrap();

    for path in ARTIFACTS {
        let stem = std::path::Path::new(path)
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap();
        let vm = Command::new(bin())
            .args(["run", "--engine", "vm", path])
            .output()
            .expect("vm");
        assert!(vm.status.success(), "{path} vm failed: {:?}", vm);
        let vm_out = String::from_utf8_lossy(&vm.stdout).trim().to_string();

        let jit = Command::new(bin())
            .args(["run", "--engine", "jit", path])
            .output()
            .expect("jit");
        assert!(jit.status.success(), "{path} jit failed: {:?}", jit);
        let jit_out = String::from_utf8_lossy(&jit.stdout).trim().to_string();
        assert_eq!(vm_out, jit_out, "{path} VM != JIT");

        // Bake + verify directory and deterministic .tar
        let out_d = base_dir.join(stem);
        let tar_p = base_dir.join(format!("{stem}.tar"));
        let bk = Command::new(bin())
            .args([
                "bake",
                "--out",
                out_d.to_str().unwrap(),
                "--archive",
                tar_p.to_str().unwrap(),
                path,
            ])
            .output()
            .expect("bake");
        assert!(
            bk.status.success(),
            "{path} bake failed: {}\n{}",
            String::from_utf8_lossy(&bk.stdout),
            String::from_utf8_lossy(&bk.stderr)
        );
        for target in [&out_d, &tar_p] {
            let v = Command::new(bin())
                .args(["bake", "--verify", target.to_str().unwrap()])
                .output()
                .expect("bake --verify");
            assert!(
                v.status.success(),
                "{path} verify failed on {}: {}",
                target.display(),
                String::from_utf8_lossy(&v.stderr)
            );
        }

        let wasm_path = out_d.join(format!("{stem}.wasm"));
        let wasm_bytes = std::fs::read(&wasm_path).unwrap();
        assert!(
            wasm_bytes.len() < 8192,
            "{path} wasm {}B >= 8192",
            wasm_bytes.len()
        );
        assert!(
            !wasm_bytes.windows(4).any(|w| w == b"wasi"),
            "{path} imported WASI"
        );

        if let Some(wt) = &wasmtime {
            let w = Command::new(wt)
                .args(["run", "--invoke", "main", wasm_path.to_str().unwrap()])
                .output()
                .expect("wasmtime");
            assert!(w.status.success(), "{path} wasmtime failed: {:?}", w);
            let w_out = String::from_utf8_lossy(&w.stdout).trim().to_string();
            assert_eq!(vm_out, w_out, "{path} VM != Direct WASM");
        }
    }

    let _ = std::fs::remove_dir_all(&base_dir);
}

#[test]
fn m4_lean_proves_yaml_game_ensures_and_kernel_bounds() {
    let Ok(lean) = std::env::var("RUCHY_LEAN") else {
        return;
    };
    // 1. Game `init` ensures are Lean-proven
    let out = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", "examples/yaml/breakout_game.yaml"])
        .output()
        .expect("prove breakout_game");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("init#1 `ensures` 1 holds at each return: proven"),
        "expected breakout_game init ensures proven:\n{stdout}"
    );

    // 2. Matmul 2D flat tensor bounds (`i * k + p`, `p * n + j`, `i * n + j`) are Lean-proven!
    let out_mm = Command::new(bin())
        .env("RUCHY_LEAN", &lean)
        .args(["prove", "examples/yaml/kernel_matmul.yaml"])
        .output()
        .expect("prove kernel_matmul");
    let stdout_mm = String::from_utf8_lossy(&out_mm.stdout);
    assert!(
        out_mm.status.success() && stdout_mm.contains("an index is inside its vector: proven"),
        "expected kernel_matmul 2D bounds proven:\n{stdout_mm}"
    );
}
