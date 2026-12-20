//! Wave 47 (v5.47.0) Mega-Milestone:
//! 1. 170-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM constant-folded scalar conversions (`int_to_f64`, `f64_to_f32`, `f32_to_f64`, `nat`).
//! 3. Prover Power 32.0: dead-branch exact state preservation in `vc::join_val`.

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
fn wave47_flagship_170_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/odd_even_sort_10.ruchy",
        "examples/wasm/pancake_sort_10.ruchy",
        "examples/wasm/cycle_sort_8.ruchy",
        "examples/wasm/moore_voting_12.ruchy",
        "examples/wasm/catalan_triangulations.ruchy",
        "examples/wasm/mobius_sieve_32.ruchy",
        "examples/wasm/legendre_symbol_mod.ruchy",
        "examples/wasm/chebyshev_clenshaw_6.ruchy",
        "examples/wasm/euler_rk3_heun.ruchy",
        "examples/wasm/simpson_38_rule.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave47_sims_{}", std::process::id()));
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
fn wave47_direct_wasm_folded_scalar_conversions_prune_dead_branch() {
    let big_dead = r#"def main : Int :=
  let a := int_to_f64 7
  let b := f64_to_f32 (a + 0.5)
  let c := f32_to_f64 b
  if c == 7.5 then 42 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 3 + 1
    s
"#;
    let small_dead = r#"def main : Int :=
  let a := int_to_f64 7
  let b := f64_to_f32 (a + 0.5)
  let c := f32_to_f64 b
  if c == 7.5 then 42 else 0
"#;
    let b_big = emit_direct_src(big_dead);
    let b_small = emit_direct_src(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected folded int_to_f64/f64_to_f32/f32_to_f64 to prune dead loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w47_conv_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_big).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "42");
    }
}

#[test]
fn wave47_prover_power_32_dead_branch_exact_state() {
    let src = r#"def choose (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let idx := if 2 + 2 == 4 then j else 999
  v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w47_vc32_{}.ruchy", std::process::id()));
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
            "Prover Power 32.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
