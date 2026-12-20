//! Wave 52 (v5.52.0) Mega-Milestone:
//! 1. 220-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM folded `UnOp::Not` & IEEE-754 exact `f64`/`f32` identity peepholes (`* 1.0`, `/ 1.0`, `* -1.0`).
//! 3. Prover Power 37.0: symbolic double-negation cancellation `--x == x` in `vc::negated`.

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
fn wave52_flagship_220_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/intro_partition_10.ruchy",
        "examples/wasm/kth_largest_heap_10.ruchy",
        "examples/wasm/trapping_rain_12.ruchy",
        "examples/wasm/jump_game_min_10.ruchy",
        "examples/wasm/burst_balloons_dp_6.ruchy",
        "examples/wasm/word_break_dp_12.ruchy",
        "examples/wasm/tonelli_shanks_mod.ruchy",
        "examples/wasm/lucas_numbers_mat.ruchy",
        "examples/wasm/rk4_duffing_osc.ruchy",
        "examples/wasm/lobatto_quad_4pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave52_sims_{}", std::process::id()));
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
fn wave52_direct_wasm_float_identity_peepholes_and_folded_not() {
    let src = r#"def scale (x : f64) : f64 :=
  let a := x * 1.0
  let b := a / 1.0
  let c := b * -1.0
  if !false then c else 0.0

def main : f64 := scale 3.5
"#;
    let wasm = emit_direct_src(src);
    assert!(
        wasm.len() < 512,
        "expected compact wasm, got {}",
        wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w52_id_{}.wasm", std::process::id()));
        std::fs::write(&w, &wasm).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "-3.5");
    }
}

#[test]
fn wave52_prover_power_37_double_negation_cancellation() {
    let src = r#"def check_neg (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let y := -(-x)
  let d := y - x
  if d == 0 then 10 / (d + 1) else 0

def main : Int := check_neg 7
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w52_vc37_{}.ruchy", std::process::id()));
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
            "Prover Power 37.0 did not prove div after double-negation: {s}"
        );
    }
}
