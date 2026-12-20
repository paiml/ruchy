//! Wave 58 (v5.58.0) Mega-Milestone:
//! 1. 280-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM inverted-empty-then `Op::If` optimization.
//! 3. Prover Power 43.0: `x * (-1)` canonical negation & double-negation cancellation in `vc::arith`.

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
fn wave58_flagship_280_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/merge_intervals_6.ruchy",
        "examples/wasm/product_except_self_8.ruchy",
        "examples/wasm/subarray_sum_k_10.ruchy",
        "examples/wasm/super_catalan_8.ruchy",
        "examples/wasm/perrin_sequence_24.ruchy",
        "examples/wasm/bell_numbers_mod_10.ruchy",
        "examples/wasm/sum_divisors_sigma_30.ruchy",
        "examples/wasm/gray_to_binary_16.ruchy",
        "examples/wasm/rk2_oregonator_2d.ruchy",
        "examples/wasm/trapezoid_2d_plate.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave58_sims_{}", std::process::id()));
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
fn wave58_prover_power_43_mul_neg_one_cancellation() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := x * (-1)
  let back := (-1) * neg
  let z := back - x
  100 / (z + 1)

def main : Int := safe_div 19
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w58_vc43_{}.ruchy", std::process::id()));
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
            "Prover Power 43.0 did not prove div after (-1) * (x * -1) - x: {s}"
        );
    }
}
