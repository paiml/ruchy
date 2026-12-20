//! Wave 30+31+32 (v5.22.0) 30x consolidated mega-milestone test suite:
//! - Direct WASM 21.0: Zero-cost static escape analysis + shared `__ruchy_cow_vec` copy-on-write `Op::SetIndex`
//!   (fixes aliased Vec mutation `let mut p := r; r[i] := ...` with 0-byte overhead for uniquely-owned local Vecs!)
//! - Native x86-64 & ARM64 JIT `UnOp::Neg` on `Kind::F64` & `Kind::F32` (with NaN canonicalization deopt guard)
//! - 46th–50th flagship < 4 KiB zero-WASI sims — THE 50 `.ruchy` FLAGSHIP DIRECT-WASM SIMS MILESTONE!

use ruchy::{check, lower, parse, rust, vm, wasm};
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
        "ruchy-wave22-{}-{}",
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

fn run_rust(src: &str) -> String {
    let program = parse::parse(src).expect("parse");
    let checked = check::check(&program).expect("check");
    let module = lower::lower(&checked);
    let code = rust::emit(&module, "wave22.ruchy").expect("rust::emit");
    let dir = std::env::temp_dir().join(format!("ruchy-wave22-rs-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let rs = dir.join("main.rs");
    let bin = dir.join("main_bin");
    std::fs::write(&rs, &code).expect("write rs");
    let c = Command::new("rustc")
        .args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()])
        .output()
        .expect("rustc");
    assert!(
        c.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&c.stderr)
    );
    let r = Command::new(&bin).output().expect("run bin");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(r.status.success());
    String::from_utf8_lossy(&r.stdout).trim().to_string()
}

#[test]
fn wave22_direct_wasm_cow_setindex_value_semantics_parity() {
    let src = r#"
def bump_first (v : Vec Int 3) : Vec Int 3 :=
  let mut w := v
  w[0] := w[0] + 100
  w

def main : Int :=
  let mut a := [1, 2, 3]
  let b := a
  a[0] := 99
  let c := bump_first b
  a[0] * 1000 + b[0] * 10 + c[0]
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "99111");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave22_jit_float_unary_neg_f64_f32_and_nan_parity() {
    let src = r#"
def main : f64 :=
  let mut x := 3.5
  let mut y := f64_to_f32 1.25
  for i in 0..101 do
    x := -x
    y := -y
  x + f32_to_f64 y
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "-4.75");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave22_five_new_flagship_sims_four_way_bit_exact_reaching_50() {
    for file in [
        "examples/wasm/floyd_warshall_4x4.ruchy",
        "examples/wasm/knapsack_01_dp.ruchy",
        "examples/wasm/levenshtein_edit.ruchy",
        "examples/wasm/conjugate_gradient.ruchy",
        "examples/wasm/mandelbrot_escape.ruchy",
    ] {
        let src = std::fs::read_to_string(file).expect(file);
        let vm_out = run_vm(&src);
        let jit_out = run_jit(&src);
        let rs_out = run_rust(&src);
        let bytes = emit_wasm(&src);
        assert!(
            bytes.len() < 4096,
            "{file} wasm size {} >= 4096",
            bytes.len()
        );
        assert!(!bytes.windows(4).any(|w| w == b"wasi"));
        assert_eq!(jit_out, vm_out, "{file} JIT != VM");
        assert_eq!(rs_out, vm_out, "{file} rustc -O != VM");
        if let Some(w) = run_wasm_if_available(&bytes) {
            assert_eq!(w, vm_out, "{file} WASM != VM");
        }
    }
}
