//! Wave 55 (v5.55.0) Quarter-Millennium Milestone:
//! 1. 250-Flagship-Sim Quarter-Millennium Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `Nat`/`Fin` algebraic identity peepholes (`+ 0`, `- 0`, `* 1`).
//! 3. Prover Power 40.0: reflexive boolean equality/inequality (`p == p -> True`, `p != p -> False`) in `vc::compared`.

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
fn wave55_quarter_millennium_250_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/two_sum_sorted_12.ruchy",
        "examples/wasm/majority_n3_vote.ruchy",
        "examples/wasm/min_edit_cost_5.ruchy",
        "examples/wasm/knapsack_unbounded_20.ruchy",
        "examples/wasm/perfect_squares_dp_28.ruchy",
        "examples/wasm/catalan_parens_9.ruchy",
        "examples/wasm/fermat_factor_5959.ruchy",
        "examples/wasm/jacobsthal_mat_pow.ruchy",
        "examples/wasm/rk4_predator_3sp.ruchy",
        "examples/wasm/gauss_laguerre_2pt.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave55_sims_{}", std::process::id()));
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
fn wave55_prover_power_40_reflexive_bool_eq_ne() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) (flag : Bool) : Int :=
  let j := nat i
  let idx := if flag == flag then j else 999
  if flag != flag then 0 else v[idx]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w55_vc40_{}.ruchy", std::process::id()));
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
            "Prover Power 40.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
}
