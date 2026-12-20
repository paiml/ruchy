//! Wave 27+28+29 (v5.21.0) 30x consolidated mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT in-place COW `Ins::SetField` (strong == 1 && weak == 1) + shared-COW deopt parity
//! - Native x86-64 & ARM64 JIT `BinOp::Eq | BinOp::Ne` on `Kind::Bool`
//! - Prover Power 19.0: Lean `4.15.0` `Val::Variant` branch join across `Op::If`
//! - 41st–45th flagship < 4 KiB zero-WASI sims (45 `.ruchy` flagship Direct-WASM sims!)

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
        "ruchy-wave21-{}-{}",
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
    let code = rust::emit(&module, "wave21.ruchy").expect("rust::emit");
    let dir = std::env::temp_dir().join(format!("ruchy-wave21-rs-{}", std::process::id()));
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
fn wave21_jit_setfield_unique_and_shared_cow_plus_bool_eq_ne() {
    let src = r#"
type Box2 := { a : Int, b : Bool }
def main : Int :=
  let mut unique := { a := 0, b := true }
  for i in 0..200 do
    unique.a := unique.a + i
    unique.b := (unique.b == (i % 2 == 0)) != false
  let alias := unique
  unique.a := unique.a + 1000
  let bonus := if unique.b == alias.b && unique.a != alias.a then 1 else 0
  alias.a + unique.a + bonus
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
fn wave21_five_new_flagship_sims_four_way_bit_exact_reaching_45() {
    for file in [
        "examples/wasm/gaussian_elim_3x3.ruchy",
        "examples/wasm/newton_raphson_sys.ruchy",
        "examples/wasm/prime_sieve_count.ruchy",
        "examples/wasm/runge_kutta_sir_age.ruchy",
        "examples/wasm/bellman_ford_path.ruchy",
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
fn wave21_prover_val_variant_branch_join_across_if() {
    let src = r#"
type Wrapped := | Empty | Ready (Vec f64 ?) Nat
def read_joined (flag : Bool) : f64 :=
  let v := zeros 4
  let w := if flag then Ready v 1 else Ready v 3
  match w
    | Empty => 0.0
    | Ready buf idx => buf[idx]

def main : f64 := read_joined true + read_joined false
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave21-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("variant_join_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_joined".to_string(),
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
            txt.contains(r#""id":"read_joined#0","func":"read_joined","status":"proven""#),
            "expected variant bounds after if-branch join proven by Lean 4.15.0, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
