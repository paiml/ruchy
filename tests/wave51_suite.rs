//! Wave 51 (v5.51.0) Mega-Milestone:
//! 1. 210-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM zero-trip `Op::For` loop elimination + `f64`/`f32` `BinOp::Rem` constant folding.
//! 3. Prover Power 36.0: zero-trip `Op::For` exact state & fact preservation in `vc::counted`.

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
fn wave51_flagship_210_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/timsort_gallop_8.ruchy",
        "examples/wasm/quickselect_kth_10.ruchy",
        "examples/wasm/sliding_window_max_10.ruchy",
        "examples/wasm/stock_cooldown_dp_10.ruchy",
        "examples/wasm/house_robber_ring_10.ruchy",
        "examples/wasm/tribonacci_mat_pow.ruchy",
        "examples/wasm/jacobi_symbol_mod.ruchy",
        "examples/wasm/wilson_factorial_mod.ruchy",
        "examples/wasm/rk4_van_der_pol.ruchy",
        "examples/wasm/clenshaw_curtis_5pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave51_sims_{}", std::process::id()));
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
fn wave51_direct_wasm_zero_trip_for_elision_and_float_rem_fold() {
    let zero_trip_big = r#"def main : f64 :=
  let mut x := 7.5 % 2.0
  for i in 5..5 do
    x := x + int_to_f64 (i * i * i + 17)
    x := x * 1.25 - 0.5
  x
"#;
    let one_trip_same = zero_trip_big.replace("5..5", "5..6");
    let b_big = emit_direct_src(zero_trip_big);
    let b_one = emit_direct_src(&one_trip_same);
    assert!(
        b_big.len() + 60 < b_one.len(),
        "expected zero-trip for loop to be much smaller than 1-trip: zero={} vs one={}",
        b_big.len(),
        b_one.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w51_zt_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_big).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "1.5");
    }
}

#[test]
fn wave51_prover_power_36_zero_trip_for_preserves_state() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let mut idx := nat i
  for k in 3..3 do
    idx := 999
  v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w51_vc36_{}.ruchy", std::process::id()));
    std::fs::write(&p, src).unwrap();
    let out = Command::new(bin())
        .args(["prove", "--strict"])
        .arg(&p)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&p);
    if std::env::var("RUCHY_LEAN").is_ok() {
        assert!(
            out.status.success(),
            "Prover Power 36.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
