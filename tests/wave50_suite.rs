//! Wave 50 (v5.50.0) Bicentennial Milestone:
//! 1. 200-Flagship-Sim Bicentennial Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-bounds `Op::SetIndex` check & offset folding (`vec_lens` + `ints`).
//! 3. Prover Power 35.0: unified `True`/`False` constant-boolean handling in `vc::join_val` and `Op::Un(Not)`.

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
fn wave50_bicentennial_200_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/strand_merge_10.ruchy",
        "examples/wasm/dutch_flag_sort_12.ruchy",
        "examples/wasm/max_subarray_dc_8.ruchy",
        "examples/wasm/egg_drop_dp_2x20.ruchy",
        "examples/wasm/palindromic_subseq_8.ruchy",
        "examples/wasm/catalan_dyck_paths.ruchy",
        "examples/wasm/chinese_remainder_3.ruchy",
        "examples/wasm/fermat_primality_batch.ruchy",
        "examples/wasm/rk4_damped_pendulum.ruchy",
        "examples/wasm/weddle_quadrature_1d.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave50_sims_{}", std::process::id()));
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
fn wave50_direct_wasm_known_bounds_set_index_elides_check_and_matches_wasmtime() {
    let static_set = r#"def main : Int :=
  let mut v := [0, 0, 0, 0]
  v[0] := 10
  v[1] := 20
  v[2] := 30
  v[3] := 40
  v[0] + v[1] + v[2] + v[3]
"#;
    let dyn_set = r#"def fill4 (v0 : Vec Int 4) (i0 : Nat) (i1 : Nat) (i2 : Nat) (i3 : Nat) : Int :=
  let mut v := v0
  v[i0] := 10
  v[i1] := 20
  v[i2] := 30
  v[i3] := 40
  v[i0] + v[i1] + v[i2] + v[i3]

def main : Int :=
  fill4 [0, 0, 0, 0] 0 1 2 3
"#;
    let b_static = emit_direct_src(static_set);
    let b_dyn = emit_direct_src(dyn_set);
    assert!(
        b_static.len() + 100 < b_dyn.len(),
        "expected static known-bounds SetIndex to be much smaller: static={} vs dyn={}",
        b_static.len(),
        b_dyn.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w50_set_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_static).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "100");
    }
}

#[test]
fn wave50_prover_power_35_const_bool_not_and_dead_branch_state() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let idx := if !false then j else 999
  v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w50_vc35_{}.ruchy", std::process::id()));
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
            "Prover Power 35.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
