//! Wave 3 Pillar 7: Differential 3-way parity (Interpreter == JIT == Fused Rust)
//! across multi-stage pure pipelines, non-associative f64 reductions, and fault order.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::rust::emit;
use ruchy::vm::{run_with, Engine};
use std::process::Command;

fn assert_three_way(src: &str, tag: &str) {
    let p = parse(src).unwrap();
    let c = check(&p).unwrap();
    let m = lower(&c);
    let vm_res = run_with(&m, &mut Vec::new(), Engine::Interpreter);
    let jit_res = run_with(&m, &mut Vec::new(), Engine::Jit);
    assert_eq!(
        vm_res.as_ref().map_err(|e| e.to_string()),
        jit_res.as_ref().map_err(|e| e.to_string()),
        "VM vs JIT mismatch on {tag}"
    );
    let rs = emit(&m, &format!("{tag}.ruchy")).unwrap();
    let dir = std::env::temp_dir().join(format!("ruchy_w3p7_{}_{}", std::process::id(), tag));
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
    assert!(status.success(), "rustc failed on {tag}:\n{rs}");
    let out = Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    match vm_res {
        Ok(expected) => {
            assert!(
                out.status.success(),
                "rust binary faulted unexpectedly on {tag}"
            );
            let got = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert_eq!(got, expected, "VM vs Fused Rust mismatch on {tag}");
        }
        Err(_) => {
            assert_eq!(
                out.status.code(),
                Some(3),
                "expected FAULTED exit code 3 on {tag}"
            );
        }
    }
}

#[test]
fn non_associative_f64_multi_stage_pipelines_match_across_vm_jit_and_fused_rust() {
    let cases = [
        (
            "nonassoc_fold",
            r#"
def f1 (x : f64) : f64 := x * 0.1 + 1e-7
def f2 (x : f64) : f64 := x * x - 0.25
def comb (a : f64) (b : f64) : f64 := a * 0.999999 + b
def main : f64 :=
  let xs : Vec f64 6 := [1.0, 1e12, -1e12, 0.3333333333333333, 2.718281828, -0.5]
  fold comb 0.125 (map f2 (map f1 xs))
"#,
        ),
        (
            "four_stage_sum",
            r#"
def a (x : f64) : f64 := x + 0.5
def b (x : f64) : f64 := x * 1.25
def c (x : f64) : f64 := x - 0.125
def d (x : f64) : f64 := x * x
def main : f64 :=
  let xs : Vec f64 5 := [-2.0, -1.0, 0.0, 1.0, 2.0]
  sum (map d (map c (map b (map a xs))))
"#,
        ),
        (
            "fault_preserving_map_fold",
            r#"
def inv (x : Int) : Int := 100 / x
def add (a : Int) (b : Int) : Int := a + b
def main : Int :=
  let xs : Vec Int 4 := [2, 4, 0, 5]
  fold add 0 (map inv xs)
"#,
        ),
    ];
    for (tag, src) in cases {
        assert_three_way(src, tag);
    }
}
