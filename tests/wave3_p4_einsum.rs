//! Wave 3 Pillar 4: `einsum` transpilation + 100% `APRENDER` coverage assertion
//! (all 45 `aprender` built-ins transpiled to `#![forbid(unsafe_code)]` std-only Rust).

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
    let dir = std::env::temp_dir().join(format!("ruchy_w3p4_{}_{}", std::process::id(), tag));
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
fn all_45_aprender_builtins_are_transpiled() {
    for entry in ruchy::prelude::APRENDER {
        assert!(
            ruchy::rust::PRIMS.contains(&entry.name),
            "APRENDER built-in `{}` is missing from rust::PRIMS",
            entry.name
        );
    }
}

#[test]
fn einsum_contractions_and_errors_match_interpreter() {
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->ki\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]\n",
        "einsum_transpose_mm",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,j->i\" [2, 3] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0] [3] [1.0, 0.0, 2.0]\n",
        "einsum_matvec",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"i,i->\" [3] [1.0, 2.0, 3.0] [3] [4.0, 5.0, 6.0]\n",
        "einsum_dot",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->iz\" [2, 2] [1.0, 2.0, 3.0, 4.0] [2, 2] [5.0, 6.0, 7.0, 8.0]\n",
        "einsum_bad_sub",
    );
    assert_parity(
        "def main : Result (Vec Nat ?, Vec f32 ?) TensorError := einsum \"ij,jk->ik\" [2, 2] [1.0, 2.0, 3.0, 4.0] [3, 2] [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]\n",
        "einsum_size_err",
    );
}
