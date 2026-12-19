//! Wave 3 Pillar 3: 100% `aprender-sparse` transpilation (`masked`,
//! `observed_counts`, `filter_columns`, `column_means`, `sparse_column_means`,
//! `knn_graph`) verified bit-exact against VM.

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
    let dir = std::env::temp_dir().join(format!("ruchy_w3p3_{}_{}", std::process::id(), tag));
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
fn all_masked_sparse_and_knn_graph_match_interpreter() {
    assert_parity(
        "def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]\n",
        "masked_ok",
    );
    assert_parity(
        "def main : Result Nat SparseError := masked 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 1] [0]\n",
        "masked_err",
    );
    assert_parity(
        "def main : Result (Vec Nat ?) SparseError := observed_counts 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]\n",
        "obs_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec Nat ?, Vec f32 ?, Vec Nat ?, Vec Nat ?) SparseError := filter_columns 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0] 1\n",
        "filter_ok",
    );
    assert_parity(
        "def main : Result (Vec f64 ?) SparseError := column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0] [0, 1, 2] [1, 0]\n",
        "cmeans_ok",
    );
    assert_parity(
        "def main : Result (Vec f64 ?) SparseError := column_means 1 2 [0, 1] [0] [5.0] [0, 1] [1]\n",
        "cmeans_err",
    );
    assert_parity(
        "def main : Result (Vec f64 ?) SparseError := sparse_column_means 2 3 [0, 2, 3] [0, 2, 1] [1.0, 2.0, 3.0]\n",
        "scmeans_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 1\n",
        "knn_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec Nat ?, Vec f32 ?) KnnError := knn_graph [0.0, 1.0, 3.0, 7.0] 4 1 4\n",
        "knn_err",
    );
}
