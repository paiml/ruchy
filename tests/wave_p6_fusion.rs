//! Wave v5.7.0 Pillar 6: Pure-pipeline fusion for fold(g, init, map(f, xs))
//! and map(g, map(f, xs)), verified for zero intermediate allocation and VM parity.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::rust::emit;
use ruchy::vm::{run_with, Engine};
use std::process::Command;

fn compile_and_run_rust(rs: &str, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ruchy_p6_{}_{}", std::process::id(), tag));
    let _ = std::fs::create_dir_all(&dir);
    let src = dir.join("prog.rs");
    let bin = dir.join("prog");
    std::fs::write(&src, rs).unwrap();
    let status = Command::new("rustc")
        .args(["-O", "--edition=2021"])
        .arg(&src)
        .arg("-o")
        .arg(&bin)
        .status()
        .expect("rustc");
    assert!(status.success(), "rustc failed on {tag}:\n{rs}");
    let out = Command::new(&bin).output().expect("run binary");
    assert!(out.status.success(), "binary failed on {tag}");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn vm_out(src: &str) -> String {
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    run_with(&m, &mut Vec::new(), Engine::Interpreter).unwrap()
}

#[test]
fn fold_map_fuses_with_zero_intermediate_vec_and_matches_vm() {
    let src = r#"
def sq (x : f64) : f64 := x * x
def acc (a : f64) (b : f64) : f64 := a + b * 0.5
def main : f64 :=
  let xs : Vec f64 4 := [1.0, 2.0, 3.0, 4.0]
  fold acc 10.0 (map sq xs)
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let rs = emit(&m, "fold_map.ruchy").unwrap();
    assert!(
        !rs.contains("Vec::with_capacity"),
        "fold(g, init, map(f, xs)) must fuse with zero intermediate Vec:\n{rs}"
    );
    assert!(
        !rs.contains("dyn Fn"),
        "fused fold(map) must not box dyn Fn:\n{rs}"
    );
    let rust_res = compile_and_run_rust(&rs, "fold_map");
    let vm_res = vm_out(src);
    assert_eq!(rust_res, vm_res, "VM vs fused Rust mismatch");
    assert_eq!(rust_res, "25.0");
}

#[test]
fn map_map_fuses_into_single_vec_and_matches_vm() {
    let src = r#"
def sq (x : Int) : Int := x * x
def inc (x : Int) : Int := x + 1
def main : Vec Int 4 :=
  let xs : Vec Int 4 := [1, 2, 3, 4]
  map inc (map sq xs)
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let rs = emit(&m, "map_map.ruchy").unwrap();
    let alloc_count = rs.matches("Vec::with_capacity").count();
    assert_eq!(
        alloc_count, 1,
        "map(g, map(f, xs)) must allocate exactly 1 Vec, found {alloc_count}:\n{rs}"
    );
    assert!(
        !rs.contains("dyn Fn"),
        "fused map(map) must not box dyn Fn:\n{rs}"
    );
    let rust_res = compile_and_run_rust(&rs, "map_map");
    let vm_res = vm_out(src);
    assert_eq!(rust_res, vm_res, "VM vs fused Rust mismatch");
    assert_eq!(rust_res, "[2, 5, 10, 17]");
}
