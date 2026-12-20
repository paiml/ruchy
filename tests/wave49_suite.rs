//! Wave 49 (v5.49.0) Mega-Milestone:
//! 1. 190-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-bounds `Op::Index` check & address folding (`vec_lens` + `ints`).
//! 3. Prover Power 34.0: exact symbolic `x / x == 1` and `x % x == 0` in `vc::divided`.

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
fn wave49_flagship_190_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/pigeonhole_sort_10.ruchy",
        "examples/wasm/bucket_rank_sort_8.ruchy",
        "examples/wasm/kadane_circular_10.ruchy",
        "examples/wasm/rod_cutting_dp_12.ruchy",
        "examples/wasm/subset_sum_dp_24.ruchy",
        "examples/wasm/partition_num_dp_15.ruchy",
        "examples/wasm/pell_equation_iter.ruchy",
        "examples/wasm/collatz_max_steps_32.ruchy",
        "examples/wasm/midpoint_ode_2d.ruchy",
        "examples/wasm/gauss_legendre_3pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave49_sims_{}", std::process::id()));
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
fn wave49_direct_wasm_known_bounds_index_elides_check_and_matches_wasmtime() {
    let static_idx = r#"def main : Int :=
  let v := [11, 22, 33, 44, 55]
  v[0] + v[1] + v[2] + v[3] + v[4]
"#;
    let dyn_idx = r#"def read5 (v : Vec Int 5) (i0 : Nat) (i1 : Nat) (i2 : Nat) (i3 : Nat) (i4 : Nat) : Int :=
  v[i0] + v[i1] + v[i2] + v[i3] + v[i4]

def main : Int :=
  let v := [11, 22, 33, 44, 55]
  read5 v 0 1 2 3 4
"#;
    let b_static = emit_direct_src(static_idx);
    let b_dyn = emit_direct_src(dyn_idx);
    assert!(
        b_static.len() + 80 < b_dyn.len(),
        "expected static known-bounds indexing to be much smaller: static={} vs dyn={}",
        b_static.len(),
        b_dyn.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w49_idx_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_static).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "165");
    }
}

#[test]
fn wave49_prover_power_34_self_div_and_self_rem() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i + 1
  let one := j / j
  let zero := j % j
  if zero == 0 then v[one] else v[zero]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w49_vc34_{}.ruchy", std::process::id()));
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
            "Prover Power 34.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
