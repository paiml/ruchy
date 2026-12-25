//! Phase 4B — Pure-YAML 2-token scaled dot-product attention head:
//! < 2 KiB Direct WASM, 0-ULP VM==JIT parity, and zero-framework `ruchy bake --html`.

use crate::four::bin;
use std::process::Command;

#[test]
fn phase4b_pure_yaml_attention_head_sub_2kib_wasm_and_html_bake() {
    let file = "examples/yaml/sovereign_attention_head.yaml";
    let src = std::fs::read_to_string(file).expect("read yaml");
    let ast = ruchy::yaml::parse(&src).expect("parse yaml");
    let checked = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&checked);

    let vm = ruchy::vm::run(&module).expect("vm");
    let mut sink = Vec::new();
    let jit = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit).expect("jit");
    assert_eq!(vm, jit, "attention head VM != JIT");

    let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("direct wasm");
    assert!(
        wasm.len() < 2048,
        "attention head Direct WASM must be < 2 KiB, got {} B",
        wasm.len()
    );

    let out_html = std::env::temp_dir().join("ruchy_phase4b_attn.html");
    let out = Command::new(bin())
        .args([
            "bake",
            "--strict",
            "--html",
            out_html.to_str().unwrap(),
            file,
        ])
        .output()
        .expect("bake --html");
    assert!(
        out.status.success(),
        "bake --html failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let html = std::fs::read_to_string(&out_html).expect("read html");
    assert!(html.contains("<canvas") && html.contains("REPLAY_LOG"));
    let _ = std::fs::remove_file(&out_html);
}
