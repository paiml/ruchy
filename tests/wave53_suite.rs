//! Wave 53 (v5.53.0) Mega-Milestone:
//! 1. 230-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM empty `Op::Block` & self-`Op::Move` elision.
//! 3. Prover Power 38.0: boolean equality/inequality with constant `True`/`False` simplification in `vc::compared`.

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
fn wave53_flagship_230_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/merge_k_sorted_3x4.ruchy",
        "examples/wasm/next_permutation_8.ruchy",
        "examples/wasm/container_water_10.ruchy",
        "examples/wasm/decode_ways_dp_10.ruchy",
        "examples/wasm/unique_paths_grid_6.ruchy",
        "examples/wasm/min_path_sum_5x5.ruchy",
        "examples/wasm/binary_gcd_stein.ruchy",
        "examples/wasm/continued_frac_sqrt2.ruchy",
        "examples/wasm/rk4_brusselator_2d.ruchy",
        "examples/wasm/radau_quad_3pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave53_sims_{}", std::process::id()));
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
fn wave53_prover_power_38_bool_const_eq_ne_simplification() {
    let src = r#"def pick (v : Vec Int 4) (i : Nat) : Int :=
  let ok := (i < 4) == true
  let bad := (ok == false) != false
  if !bad then v[i] else 0

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w53_vc38_{}.ruchy", std::process::id()));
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
            "Prover Power 38.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
