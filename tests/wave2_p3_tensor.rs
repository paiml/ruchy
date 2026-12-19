//! Wave 2 Pillar 3: `aprender-tensor` transpilation (`tensor`, `reshape`,
//! `matmul`, `batch_matmul`, `outer`, `trace`) verified bit-exact against VM.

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
    let dir = std::env::temp_dir().join(format!("ruchy_w2p3_{}_{}", std::process::id(), tag));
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
fn tensor_reshape_matmul_batch_matmul_outer_and_trace_match_interpreter() {
    assert_parity(
        "def main : Result (Vec f32 ?) TensorError := tensor [2, 2] [1.0, 2.0, 3.0, 4.0]\n",
        "tensor_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) TensorError := tensor [2, 3] [1.0, 2.0, 3.0, 4.0]\n",
        "tensor_err",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [4]\n",
        "reshape_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?) TensorError := reshape [2, 2] [1.0, 2.0, 3.0, 4.0] [3]\n",
        "reshape_err",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]\n",
        "matmul_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := matmul [2, 2] [1.0, 2.0, 3.0, 4.0] [1, 4] [5.0, 6.0, 7.0, 8.0]\n",
        "matmul_err",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := batch_matmul [1, 2, 2] [1.0, 2.0, 3.0, 4.0] [1, 2, 2] [5.0, 6.0, 7.0, 8.0]\n",
        "bmm_ok",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := outer [2] [1.0, 2.0] [3] [3.0, 4.0, 5.0]\n",
        "outer_ok",
    );
    assert_parity(
        "def main : Result f32 TensorError := trace [2, 2] [1.0, 2.0, 3.0, 4.0]\n",
        "trace_ok",
    );
    assert_parity(
        "def main : Result f32 TensorError := trace [1, 4] [1.0, 2.0, 3.0, 4.0]\n",
        "trace_err",
    );
}
