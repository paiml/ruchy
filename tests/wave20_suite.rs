//! Wave 24+25+26 (v5.20.0) 30x consolidated mega-milestone test suite:
//! - Native x86-64 & ARM64 JIT `Ins::IsVariant` & `Ins::Payload` on `#[repr(C, u64)] Value::Variant(u32, AggRc)` (Miri-verified!)
//! - Prover Power 18.0: Lean `4.15.0` `Val::Fields` field-by-field join across `Op::If` branches
//! - 35th–40th flagship < 4 KiB zero-WASI sims (40 `.ruchy` flagship Direct-WASM sims milestone!)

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
        "ruchy-wave20-{}-{}",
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
    let code = rust::emit(&module, "wave20.ruchy").expect("rust::emit");
    let dir = std::env::temp_dir().join(format!("ruchy-wave20-rs-{}", std::process::id()));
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
fn wave20_native_jit_isvariant_and_payload_parity_on_heavy_match() {
    let src = r#"
type Expr := | Num Int | Add Int Int | Mul Int Int
def eval_one (e : Expr) : Int :=
  match e
    | Num x => x
    | Add a b => a + b
    | Mul a b => a * b

def main : Int :=
  let mut acc := 0
  for i in 0..500 do
    let e := if i % 3 == 0 then Num i else if i % 3 == 1 then Add i 7 else Mul i 2
    acc := acc + eval_one e
  acc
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
fn wave20_six_new_flagship_sims_four_way_bit_exact_reaching_40() {
    for file in [
        "examples/wasm/rk4_orbital_2body.ruchy",
        "examples/wasm/black_scholes_mc.ruchy",
        "examples/wasm/bezier_curve_eval.ruchy",
        "examples/wasm/huffman_tree_sum.ruchy",
        "examples/wasm/crc32_checksum.ruchy",
        "examples/wasm/k_means_1d.ruchy",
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
fn wave20_prover_val_fields_join_across_if_branches() {
    let src = r#"
type State := { idx : Nat, data : Vec f64 ? }
def read_after_branch (flag : Bool) : f64 :=
  let mut st := { idx := 0, data := zeros 4 }
  if flag then
    st.idx := 1
  else
    st.idx := 3
  st.data[st.idx]

def main : f64 := read_after_branch true + read_after_branch false
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave20-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("branch_fields_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_after_branch".to_string(),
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
            txt.contains(
                r#""id":"read_after_branch#0","func":"read_after_branch","status":"proven""#
            ),
            "expected record bounds after if-branch proven by Lean 4.15.0, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
