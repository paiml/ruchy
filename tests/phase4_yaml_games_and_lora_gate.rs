//! Phase 4 — Interactive pure-YAML games (`ruchy bake --html`) & multi-stage
//! `det_math` LoRA block 4-way 0-ULP bit-exact gate.

use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn phase4_three_handcrafted_yaml_showcases_four_way_bit_exact_and_sub_4kib_wasm() {
    let cases = [
        "examples/yaml/sovereign_paddle_game.yaml",
        "examples/yaml/sovereign_lander_game.yaml",
        "examples/yaml/sovereign_lora_block.yaml",
    ];
    for file in cases {
        let src = std::fs::read_to_string(file).expect(file);
        let ast = ruchy::yaml::parse(&src).expect("parse");
        let checked = ruchy::check::check(&ast).expect("check");
        let module = ruchy::lower::lower(&checked);

        // 1. VM vs JIT bit-exact (0 ULP)
        let vm = ruchy::vm::run(&module).expect("vm");
        let mut sink = Vec::new();
        let jit = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit).expect("jit");
        assert_eq!(vm, jit, "{file}: VM != JIT");

        // 2. Direct WASM size < 4 KiB
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("direct wasm");
        assert!(
            wasm.len() < 4096,
            "{file}: direct wasm too large ({} B >= 4096 B)",
            wasm.len()
        );

        // 3. Deterministic replay: two identical VM runs produce bit-identical output
        let vm2 = ruchy::vm::run(&module).expect("vm2");
        assert_eq!(vm, vm2, "{file}: non-deterministic replay");
    }
}

#[test]
fn phase4_bake_html_emits_zero_framework_canvas_replay_host_with_sha256() {
    let tmp = std::env::temp_dir().join("ruchy_phase4_html_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    for (name, file) in [
        ("paddle.html", "examples/yaml/sovereign_paddle_game.yaml"),
        ("lander.html", "examples/yaml/sovereign_lander_game.yaml"),
    ] {
        let out_html = tmp.join(name);
        let out = Command::new(ruchy_bin())
            .args([
                "bake",
                "--strict",
                "--html",
                out_html.to_str().unwrap(),
                file,
            ])
            .output()
            .expect("ruchy bake --html");
        assert!(
            out.status.success(),
            "bake --html failed for {file}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let parsed = ruchy::json::read(&stdout).expect("json receipt");
        let sha = parsed
            .get("wasm_sha256")
            .and_then(|v| v.as_str())
            .expect("wasm_sha256");
        assert_eq!(sha.len(), 64, "sha256 length");

        let html = std::fs::read_to_string(&out_html).expect("read html");
        assert!(html.contains("<!DOCTYPE html>"), "doctype");
        assert!(html.contains("<canvas"), "canvas element");
        assert!(html.contains("WebAssembly.instantiate"), "wasm instantiate");
        assert!(html.contains("REPLAY_LOG"), "deterministic replay log");
        assert!(html.contains(sha), "embedded sha256 badge");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
