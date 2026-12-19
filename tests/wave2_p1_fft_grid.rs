//! Wave 2 Pillar 1: 100% aprender-fft transpilation (`fft2`, `fft3`, `ifft3`, `fft_batched`)
//! verified bit-exact against the interpreter (including error variants).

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
    let dir = std::env::temp_dir().join(format!("ruchy_w2p1_{}_{}", std::process::id(), tag));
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
fn fft2_fft3_ifft3_and_fft_batched_match_interpreter() {
    assert_parity(
        "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2\n",
        "fft2_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft2 [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 4\n",
        "fft2_err",
    );
    assert_parity(
        "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft3 [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2\n",
        "fft3_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?, Vec f32 ?) FftError := ifft3 [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0] [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] 2 2 2\n",
        "ifft3_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0, 4.0] [0.0, 0.0, 0.0, 0.0] 2 2 false\n",
        "batched_ok",
    );
    assert_parity(
        "def main : Result (Vec f32 ?, Vec f32 ?) FftError := fft_batched [1.0, 2.0, 3.0] [0.0, 0.0, 0.0] 3 1 false\n",
        "batched_err",
    );
}
