//! Wave 48 (v5.48.0) Mega-Milestone:
//! 1. 180-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-length `Op::Len` constant folding (`List`, `zeros`, `fill`, `Move`, `SetIndex`).
//! 3. Prover Power 33.0: exact symbolic `x / 1 == x`, `x % 1 == 0`, `0 / y == 0`, `0 % y == 0` in `vc::divided`.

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
fn wave48_flagship_180_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/timsort_runs_10.ruchy",
        "examples/wasm/stooge_sort_8.ruchy",
        "examples/wasm/binary_search_lower.ruchy",
        "examples/wasm/lis_patience_10.ruchy",
        "examples/wasm/coin_change_dp_30.ruchy",
        "examples/wasm/matrix_chain_4.ruchy",
        "examples/wasm/lucas_lehmer_m13.ruchy",
        "examples/wasm/carmichael_totient_16.ruchy",
        "examples/wasm/adams_bashforth_2.ruchy",
        "examples/wasm/boole_quadrature_1d.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave48_sims_{}", std::process::id()));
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
fn wave48_direct_wasm_folded_vec_len_prunes_dead_branch() {
    let big_dead = r#"def main : Int :=
  let v := [10, 20, 30, 40, 50]
  if v.len == 5 then 77 else
    let mut s := 0
    for i in 0..40 do
      s := s + i * 5 + 3
    s
"#;
    let small_dead = r#"def main : Int :=
  let v := [10, 20, 30, 40, 50]
  if v.len == 5 then 77 else 0
"#;
    let b_big = emit_direct_src(big_dead);
    let b_small = emit_direct_src(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected folded v.len to prune dead loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w48_len_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_big).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "77");
    }
}

#[test]
fn wave48_prover_power_33_div_rem_identities() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let q := j / 1
  let r := j % 1
  let z := 0 / (j + 1)
  if r == z then v[q] else v[z]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w48_vc33_{}.ruchy", std::process::id()));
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
            "Prover Power 33.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
