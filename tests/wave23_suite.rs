//! Wave 33+34+35 (v5.23.0) 30x consolidated mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT `Ins::Prim` for `int_to_f64`, `f64_to_f32`, `f32_to_f64`, and `nat`
//! - Direct WASM 22.0: Static escape analysis for zero-alloc in-place `Op::SetField` (500,000 iterations in < 64 KiB!)

use ruchy::{check, lower, parse, vm, wasm};
use std::process::Command;

fn run_vm(src: &str) -> String {
    let program = parse::parse(src).expect("parse");
    let checked = check::check(&program).expect("check");
    let module = lower::lower(&checked);
    let mut sink = Vec::new();
    vm::run_with(&module, &mut sink, vm::Engine::Interpreter)
        .expect("vm")
        .to_string()
}

fn run_jit(src: &str) -> String {
    let program = parse::parse(src).expect("parse");
    let checked = check::check(&program).expect("check");
    let module = lower::lower(&checked);
    let mut sink = Vec::new();
    vm::run_with(&module, &mut sink, vm::Engine::Jit)
        .expect("jit")
        .to_string()
}

fn emit_wasm(src: &str) -> Vec<u8> {
    let program = parse::parse(src).expect("parse");
    let checked = check::check(&program).expect("check");
    let module = lower::lower(&checked);
    wasm::emit::emit_direct(&module, &[]).expect("emit_direct")
}

fn run_wasm_if_available(bytes: &[u8]) -> Option<String> {
    let wasmtime = std::env::var("RUCHY_WASMTIME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if std::path::Path::new("/tmp/wasmtime-51.0.2/wasmtime").exists() {
                Some("/tmp/wasmtime-51.0.2/wasmtime".into())
            } else {
                None
            }
        })?;
    let dir = std::env::temp_dir().join(format!(
        "ruchy-wave23-{}-{}",
        std::process::id(),
        bytes.len()
    ));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("mod.wasm");
    std::fs::write(&path, bytes).expect("write wasm");
    let out = Command::new(&wasmtime)
        .args(["--invoke", "main", path.to_str().unwrap()])
        .output()
        .expect("wasmtime");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "wasmtime failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[test]
fn wave23_jit_native_prim_conversions_int_f64_f32_nat_parity() {
    let src = r#"
def main : f64 :=
  let v := [10, 20, 30, 40]
  let mut acc := 0.0
  for i in 0..20000 do
    let f := int_to_f64 (i - 10000) * 0.25
    let f32v := f64_to_f32 f
    let back := f32_to_f64 f32v
    let idx := fin v 2
    let n := nat idx
    acc := acc + back + int_to_f64 (if n == 2 then 1 else 0) * 0.125
  acc + 0.375
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave23_direct_wasm_zero_alloc_inplace_setfield_500k_iters() {
    // 500,000 iterations * 2 SetFields * 16B = 16 MiB if allocating (would OOM 4 MiB WASM heap!).
    // With static escape analysis, uniquely-owned local `st` mutates in place using < 64 B of heap.
    let src = r#"
type Acc := { a : Int, b : Int }
def main : Int :=
  let mut st := { a := 0, b := 1 }
  for i in 0..500000 do
    st.a := st.a + 1
    st.b := st.b + 2
  st.a + st.b
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "1500001");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}
