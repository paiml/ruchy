//! Wave 18+19+20 (v5.18.0) 30x consolidated mega-release test suite:
//! - Direct WASM 19.0: Core WASM 1.0 MVP `SEC_TABLE` + `SEC_ELEM` + `call_indirect` for dynamic `Ty::Fn` parameters
//! - Direct WASM 19.1: Native capturing closures (`Op::Closure`) in `Op::CallReg`, `map`, and `fold`
//! - Prover Power 16.0: Lean `4.15.0` `Val::Variant` propagation through `Op::Variant` + `match` / `Op::Payload`
//! - 28th–31st flagship < 4 KiB zero-WASI sims (30 `.ruchy` flagship Direct-WASM sims milestone!)

use ruchy::{check, cli, lower, parse, rust, vm, wasm};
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
        "ruchy-wave18-{}-{}",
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
    let code = rust::emit(&module, "wave18.ruchy").expect("rust::emit");
    let dir = std::env::temp_dir().join(format!("ruchy-wave18-rs-{}", std::process::id()));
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
fn wave18_direct_wasm_call_indirect_and_dynamic_map_fold() {
    let src = r#"
def apply_twice (f : Int -> Int) (x : Int) : Int := f (f x)
def run_map_fold (f : Int -> Int) (g : Int -> Int -> Int) (xs : Vec Int 4) : Int :=
  fold g 0 (map f xs)
def inc (x : Int) : Int := x + 3
def dbl (x : Int) : Int := x * 2
def add (a : Int) (b : Int) : Int := a + b
def main : Int :=
  apply_twice inc 10 + apply_twice dbl 5 + run_map_fold dbl add [1, 2, 3, 4]
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "56");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave18_direct_wasm_capturing_closures_in_callreg_map_fold() {
    let src = r#"
def main : Int :=
  let scale := 5
  let bias := 2
  let f := fun x => x * scale + bias
  let ys := map (fun x => x * scale - bias) [1, 2, 3, 4]
  let total_y := fold (fun acc x => acc + x + bias) 0 ys
  f 10 + total_y
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "102");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave18_four_new_flagship_sims_four_way_bit_exact() {
    for file in [
        "examples/wasm/simpson_quadrature.ruchy",
        "examples/wasm/bisection_root.ruchy",
        "examples/wasm/spring_cloth_1d.ruchy",
        "examples/wasm/matrix_2d_stencil.ruchy",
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

#[test]
fn wave18_prover_val_variant_through_match_payload() {
    let src = r#"
type MaybeBuf := | Empty | Ready (Vec f64 ?) Nat
def read_wrapped (i : Nat) : f64 requires i < 4 :=
  let wrapped := Ready (zeros 4) i
  match wrapped
    | Empty => 0.0
    | Ready buf idx => buf[idx]

def main : f64 := read_wrapped 2
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave18-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("variant_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "lean".to_string(),
            "--only".to_string(),
            "read_wrapped".to_string(),
            file.to_str().unwrap().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "lean stderr: {}", String::from_utf8_lossy(&err));
    let lean_out = String::from_utf8_lossy(&out);
    assert!(
        lean_out.contains("read_wrapped"),
        "expected Lean theorem for variant payload bounds:\n{lean_out}"
    );

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_wrapped".to_string(),
                "--format".to_string(),
                "json".to_string(),
                file.to_str().unwrap().to_string(),
            ],
            &mut pout,
            &mut perr,
        );
        assert_eq!(pcode, 0, "prove stderr: {}", String::from_utf8_lossy(&perr));
        let txt = String::from_utf8_lossy(&pout);
        assert!(
            txt.contains(r#""id":"read_wrapped#1","func":"read_wrapped","status":"proven""#),
            "expected variant payload bounds proven by Lean 4.15.0, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
