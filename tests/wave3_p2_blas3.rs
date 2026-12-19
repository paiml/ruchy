//! Wave 3 Pillar 2: 100% `aprender-solve` BLAS-3 transpilation
//! (`syrk`, `syr2k`, `trmm`, `symm`, `trsm`) verified bit-exact against VM.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::rust::emit;
use ruchy::vm::{run_with, Engine};
use std::process::Command;

fn assert_parity(src: &str, tag: &str) {
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let vm_out = run_with(&m, &mut Vec::new(), Engine::Interpreter).unwrap();
    let rs = emit(&m, &format!("{tag}.ruchy")).unwrap();
    let dir = std::env::temp_dir().join(format!("ruchy_w3p2_{}_{}", std::process::id(), tag));
    let _ = std::fs::create_dir_all(&dir);
    let rs_path = dir.join("prog.rs");
    let bin_path = dir.join("prog");
    std::fs::write(&rs_path, &rs).unwrap();
    let status = Command::new("rustc")
        .args(["-O", "--edition=2021"])
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .status()
        .unwrap();
    assert!(status.success(), "rustc failed for {tag}:\n{rs}");
    let out = Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "binary failed for {tag}");
    let rust_out = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert_eq!(rust_out, vm_out, "VM vs transpiled Rust mismatch for {tag}");
}

#[test]
fn blas3_syrk_syr2k_trmm_symm_and_trsm_match_interpreter() {
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0, 4.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]\n",
        "syrk_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := syrk [1.0, 2.0, 3.0] 2 2 2.0 3.0 [1.0, 1.0, 1.0, 1.0]\n",
        "syrk_err",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := syr2k [1.0, 2.0, 3.0, 4.0] [1.0, 0.0, 0.0, 1.0] 2 2 1.0 0.0 [0.0, 0.0, 0.0, 0.0]\n",
        "syr2k_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := trmm [2.0, 9.0, 3.0, 4.0] 2 2 2.0 [1.0, 2.0, 3.0, 4.0]\n",
        "trmm_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := symm [1.0, 2.0, 2.0, 3.0] [1.0, 2.0] 2 1 2.0 1.0 [1.0, 1.0]\n",
        "symm_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := trsm [2.0, 9.0, 3.0, 4.0] 2 2 Lower Stored [2.0, 4.0, 15.0, 22.0]\n",
        "trsm_lower",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SolveError := trsm [0.0, 0.0, 0.0, 0.0] 2 1 Upper Stored [1.0, 1.0]\n",
        "trsm_sing",
    );
}
