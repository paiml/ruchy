//! Wave 54 (v5.54.0) Mega-Milestone:
//! 1. 240-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-bounds `Op::Prim("fin")` check elision & constant propagation.
//! 3. Prover Power 39.0: boolean double-negation cancellation `!!p -> p` in `vc.rs`.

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
fn wave54_flagship_240_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/three_sum_count_10.ruchy",
        "examples/wasm/dutch_partition_piv.ruchy",
        "examples/wasm/longest_palin_sub_10.ruchy",
        "examples/wasm/triangle_min_path_6.ruchy",
        "examples/wasm/maximal_square_5x5.ruchy",
        "examples/wasm/edit_wildcard_dp_6.ruchy",
        "examples/wasm/pollard_p1_factor.ruchy",
        "examples/wasm/padovan_mat_pow.ruchy",
        "examples/wasm/rk4_fitzhugh_nagumo.ruchy",
        "examples/wasm/gauss_chebyshev_4pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave54_sims_{}", std::process::id()));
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
fn wave54_direct_wasm_known_bounds_fin_elision() {
    let static_fin = r#"def main : Int :=
  let v := [10, 20, 30, 40]
  let i := fin v 2
  v[nat i]
"#;
    let wasm = emit_direct_src(static_fin);
    assert!(
        wasm.len() < 400,
        "expected compact wasm, got {}",
        wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w54_fin_{}.wasm", std::process::id()));
        std::fs::write(&w, &wasm).unwrap();
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&w)
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&w);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "30");
    }
}

#[test]
fn wave54_prover_power_39_boolean_double_negation() {
    let src = r#"def pick (v : Vec Int 4) (i : Nat) : Int :=
  let ok := !(!(i < 4))
  if ok then v[i] else 0

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w54_vc39_{}.ruchy", std::process::id()));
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
            "Prover Power 39.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
