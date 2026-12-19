//! Wave 2 Pillar 2: `aprender-sparse` transpilation (`csr`, `sparse_identity`,
//! `sparse_dense`, `spmm`, `spgemm`) verified bit-exact against the interpreter.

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
    let dir = std::env::temp_dir().join(format!("ruchy_w2p2_{}_{}", std::process::id(), tag));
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
fn sparse_csr_identity_dense_spmm_and_spgemm_match_interpreter() {
    assert_parity(
        "def main : Result Nat SparseError := csr 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n",
        "csr_ok",
    );
    assert_parity(
        "def main : Result Nat SparseError := csr 2 3 [0, 3, 2] [0, 2, 1] [1.0, 2.0, 3.0]\n",
        "csr_err",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 2\n",
        "ident_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := sparse_identity 4294967296\n",
        "ident_err",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SparseError := sparse_dense 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n",
        "dense_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 2\n",
        "spmm_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) SparseError := spmm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] 3\n",
        "spmm_err",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 3 3 [0, 1, 2, 3] [0, 1, 2] [1.0, 1.0, 1.0]\n",
        "spgemm_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) SparseError := spgemm 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n",
        "spgemm_err",
    );
}
