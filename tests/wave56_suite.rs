//! Wave 56 (v5.56.0) Mega-Milestone:
//! 1. 260-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `Ty::Bool` equality/inequality constant & reflexive folding (`b == b`, `true == false`).
//! 3. Prover Power 41.0: additive inverse cancellation `x + (-x) == 0` in `vc::arith`.

use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

fn emit_direct_src(src: &str) -> Vec<u8> {
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    ruchy::wasm::emit::emit_direct(&module, &[]).expect("emit_direct")
}

#[test]
fn wave56_flagship_260_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/four_sum_count_8.ruchy",
        "examples/wasm/spiral_matrix_4x4.ruchy",
        "examples/wasm/rotate_matrix_4x4.ruchy",
        "examples/wasm/pascal_diag_fib.ruchy",
        "examples/wasm/catalan_ballot_7.ruchy",
        "examples/wasm/motzkin_dp_10.ruchy",
        "examples/wasm/carmichael_561_test.ruchy",
        "examples/wasm/pell_lucas_mat_pow.ruchy",
        "examples/wasm/rk2_rossler_3d.ruchy",
        "examples/wasm/gauss_hermite_3pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave56_sims_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    for path in sims {
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let wasm = emit_direct_src(&src);
        assert!(
            wasm.len() < 4096,
            "{path} wasm {} bytes >= 4096",
            wasm.len()
        );
        assert!(
            !wasm.windows(4).any(|w| w == b"wasi"),
            "{path} must have zero WASI imports"
        );
        let vm = Command::new(bin())
            .args(["run", "--engine", "vm", path])
            .output()
            .expect("vm");
        assert!(vm.status.success(), "vm failed on {path}: {:?}", vm);
        let jit = Command::new(bin())
            .args(["run", "--engine", "jit", path])
            .output()
            .expect("jit");
        assert!(jit.status.success(), "jit failed on {path}: {:?}", jit);
        assert_eq!(vm.stdout, jit.stdout, "VM vs JIT mismatch on {path}");
        if let Some(ref wt) = wasmtime {
            let stem = Path::new(path).file_stem().unwrap().to_str().unwrap();
            let wasm_path = tmp.join(format!("{stem}.wasm"));
            std::fs::write(&wasm_path, &wasm).expect("write wasm");
            let out = Command::new(wt)
                .args(["--invoke", "main"])
                .arg(&wasm_path)
                .output()
                .expect("wasmtime");
            assert!(out.status.success(), "wasmtime failed on {path}: {:?}", out);
            let vm_s = String::from_utf8_lossy(&vm.stdout).trim().to_string();
            let wt_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if let (Ok(a), Ok(b)) = (vm_s.parse::<f64>(), wt_s.parse::<f64>()) {
                assert_eq!(a.to_bits(), b.to_bits(), "VM != WASM float bits on {path}");
            } else {
                assert_eq!(vm_s, wt_s, "VM != WASM on {path}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn wave56_direct_wasm_bool_reflexive_eq_prunes_dead_branch() {
    let big_dead = r#"def pick (flag : Bool) : Int :=
  if flag == flag then 55 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 7 + 1
    s

def main : Int := pick false
"#;
    let small_dead = r#"def pick (flag : Bool) : Int :=
  if flag == flag then 55 else 0

def main : Int := pick false
"#;
    let b_big = emit_direct_src(big_dead);
    let b_small = emit_direct_src(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected flag == flag to prune dead loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w56_beq_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_big).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "55");
    }
}

#[test]
fn wave56_prover_power_41_additive_inverse_cancellation() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let z := x + (-x)
  100 / (z + 1)

def main : Int := safe_div 17
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w56_vc41_{}.ruchy", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let out = Command::new(bin())
        .args(["prove"])
        .arg(&p)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&p);
    if std::env::var("RUCHY_LEAN").is_ok() {
        let s = String::from_utf8_lossy(&out.stdout);
        assert!(
            s.contains("the divisor of a `/` is not zero, and the result fits: proven"),
            "Prover Power 41.0 did not prove div after x + (-x): {s}"
        );
    }
}
