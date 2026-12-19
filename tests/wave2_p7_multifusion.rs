//! Wave 2 Pillar 7: Multi-stage pure-pipeline fusion (3+ chained maps into
//! `sum`, `fold`, or `map` with zero intermediate `Vec` and zero `dyn Fn`).

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::rust::emit;
use ruchy::vm::{run_with, Engine};
use std::process::Command;

fn compile_and_run(rs: &str, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ruchy_w2p7_{}_{}", std::process::id(), tag));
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
        .unwrap();
    assert!(status.success(), "rustc failed on {tag}:\n{rs}");
    let out = Command::new(&bin).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn three_stage_sum_map_chain_fuses_with_zero_alloc_and_matches_vm() {
    let src = r#"
def inc (x : f64) : f64 := x + 1.0
def sq (x : f64) : f64 := x * x
def half (x : f64) : f64 := x * 0.5
def main : f64 :=
  let xs : Vec f64 4 := [1.0, 2.0, 3.0, 4.0]
  sum (map half (map sq (map inc xs)))
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let vm_out = run_with(&m, &mut Vec::new(), Engine::Interpreter).unwrap();
    let rs = emit(&m, "sum3.ruchy").unwrap();
    assert!(
        !rs.contains("Vec::with_capacity"),
        "expected 0 intermediate Vec:\n{rs}"
    );
    assert!(!rs.contains("dyn Fn"), "expected 0 dyn Fn:\n{rs}");
    assert_eq!(compile_and_run(&rs, "sum3"), vm_out);
    assert_eq!(vm_out, "27.0");
}

#[test]
fn three_stage_map_chain_allocates_exactly_one_vec_and_matches_vm() {
    let src = r#"
def inc (x : Int) : Int := x + 1
def dbl (x : Int) : Int := x * 2
def sq (x : Int) : Int := x * x
def main : Vec Int 3 :=
  let xs : Vec Int 3 := [1, 2, 3]
  map sq (map dbl (map inc xs))
"#;
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let vm_out = run_with(&m, &mut Vec::new(), Engine::Interpreter).unwrap();
    let rs = emit(&m, "map3.ruchy").unwrap();
    assert_eq!(
        rs.matches("Vec::with_capacity").count(),
        1,
        "3-stage map chain must allocate exactly 1 Vec:\n{rs}"
    );
    assert!(!rs.contains("dyn Fn"), "expected 0 dyn Fn:\n{rs}");
    assert_eq!(compile_and_run(&rs, "map3"), vm_out);
    assert_eq!(vm_out, "[16, 36, 64]");
}
