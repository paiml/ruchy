//! Wave 15+16 (v5.17.0) 20x consolidated mega-release test suite:
//! - Direct WASM 17.0: User-defined Records (`Ty::Named` Record, `Op::Record`, `Op::Get`, `Op::SetField`)
//! - Direct WASM 18.0: Tagged Enums / ADTs (`Op::Variant`, `Op::IsVariant`, `Op::Payload`, `match`, recursive ADTs)
//! - Direct WASM 18.1: Structural equality (`==`, `!=`) on Tuples, Records, and Enums
//! - Prover Power 15.0: Lean 4.15.0 `Val::Fields` propagation through Tuples, Records, and `SetField`
//! - 23rd–26th flagship < 4 KiB zero-WASI sims (VM == JIT == WASM == rustc -O)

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
        "ruchy-wave15-{}-{}",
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
    let code = rust::emit(&module, "wave15.ruchy").expect("rust::emit");
    let dir = std::env::temp_dir().join(format!("ruchy-wave15-rs-{}", std::process::id()));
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
fn wave15_direct_wasm_records_and_setfield_immutability() {
    let src = r#"
type Pair a := { fst : a, snd : Int }
def main : Int :=
  let a : Pair Int := { fst := 10, snd := 20 }
  let mut b := a
  b.fst := 99
  a.fst * 1000 + b.fst * 10 + b.snd
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "11010");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave15_direct_wasm_enums_and_recursive_adt() {
    let src = r#"
type List := | Nil | Cons Int List
def build (n : Int) (acc : List) : List :=
  if n == 0 then acc else build (n - 1) (Cons n acc)
def sum_list (l : List) (acc : Int) : Int :=
  match l
    | Nil => acc
    | Cons x rest => sum_list rest (acc + x)
def main : Int := sum_list (build 50 Nil) 0
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "1275");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave15_direct_wasm_structural_eq_tuples_records_enums() {
    let src = r#"
type Pt := { x : Int, y : f64 }
type Res := | Empty | Val Int f64
def main : Int :=
  let t1 := (1, 2.5, true)
  let t2 := (1, 2.5, true)
  let t3 := (1, 3.5, true)
  let p1 := { x := 7, y := 1.25 }
  let p2 := { x := 7, y := 1.25 }
  let p3 := { x := 8, y := 1.25 }
  let r1 := Val 3 4.5
  let r2 := Val 3 4.5
  let r3 := Val 3 9.5
  let r4 := Empty
  let mut score := 0
  score := score + (if t1 == t2 then 1 else 0)
  score := score + (if t1 != t3 then 2 else 0)
  score := score + (if p1 == p2 then 4 else 0)
  score := score + (if p1 != p3 then 8 else 0)
  score := score + (if r1 == r2 then 16 else 0)
  score := score + (if r1 != r3 then 32 else 0)
  score := score + (if r1 != r4 then 64 else 0)
  score := score + (if r4 == Empty then 128 else 0)
  score
"#;
    let vm_out = run_vm(src);
    let jit_out = run_jit(src);
    assert_eq!(vm_out, "255");
    assert_eq!(jit_out, vm_out);
    let bytes = emit_wasm(src);
    assert!(bytes.len() < 4096);
    if let Some(w) = run_wasm_if_available(&bytes) {
        assert_eq!(w, vm_out);
    }
}

#[test]
fn wave15_four_flagship_sims_four_way_bit_exact() {
    for file in [
        "examples/wasm/ray_sphere_trace.ruchy",
        "examples/wasm/state_machine_fsm.ruchy",
        "examples/wasm/schrodinger_1d.ruchy",
        "examples/wasm/cellular_traffic.ruchy",
        "examples/wasm/particle_swarm_vec.ruchy",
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
fn wave15_prover_val_fields_through_tuple_record_setfield() {
    let src = r#"
type State := { idx : Nat, data : Vec f64 ? }
def read_via_record (i : Nat) : f64 requires i < 4 :=
  let v := zeros 4
  let mut st := { idx := 0, data := v }
  st.idx := i
  st.data[st.idx]

def read_via_tuple (i : Nat) : f64 requires i < 4 :=
  let p := (zeros 4, i)
  p.0[p.1]

def main : f64 := read_via_record 2 + read_via_tuple 3
"#;
    let dir = std::env::temp_dir().join(format!("ruchy-wave15-vc-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("fields_vc.ruchy");
    std::fs::write(&file, src).expect("write");

    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = cli::run(
        &[
            "lean".to_string(),
            "--only".to_string(),
            "read_via_".to_string(),
            file.to_str().unwrap().to_string(),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(code, 0, "lean stderr: {}", String::from_utf8_lossy(&err));
    let lean_out = String::from_utf8_lossy(&out);
    assert!(
        lean_out.contains("read_via_record") && lean_out.contains("read_via_tuple"),
        "expected Lean theorems for tuple/record bounds:\n{lean_out}"
    );

    if std::env::var("RUCHY_LEAN").is_ok_and(|s| !s.is_empty()) {
        let mut pout = Vec::new();
        let mut perr = Vec::new();
        let pcode = cli::run(
            &[
                "prove".to_string(),
                "--only".to_string(),
                "read_via_".to_string(),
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
            txt.contains(r#""proven_count":2"#)
                && txt.contains(
                    r#""id":"read_via_record#1","func":"read_via_record","status":"proven""#
                )
                && txt.contains(
                    r#""id":"read_via_tuple#1","func":"read_via_tuple","status":"proven""#
                ),
            "expected all tuple/record bounds proven by Lean 4.15.0, got:\n{txt}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
