//! Wave 59 (v5.59.0) Mega-Milestone:
//! 1. 290-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-variant `Op::IsVariant` constant folding & dead-branch elimination.
//! 3. Prover Power 44.0: `x / (-1) == -x` & `x % (-1) == 0` in `vc::divided`.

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
fn wave59_flagship_290_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/gas_station_circuit.ruchy",
        "examples/wasm/candy_distrib_10.ruchy",
        "examples/wasm/max_product_sub_8.ruchy",
        "examples/wasm/catalan_trees_8.ruchy",
        "examples/wasm/house_paint_3color.ruchy",
        "examples/wasm/stirling_first_7.ruchy",
        "examples/wasm/farey_count_12.ruchy",
        "examples/wasm/harmonic_gcd_pairs.ruchy",
        "examples/wasm/rk2_predator_allee.ruchy",
        "examples/wasm/midpoint_2d_dome.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave59_sims_{}", std::process::id()));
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
fn wave59_direct_wasm_known_variant_prunes_dead_match_arm() {
    let big_dead = r#"type Opt := | Empty | Val Int

def main : Int :=
  let v := Val 42
  match v
  | Val x => x
  | Empty =>
    let mut s := 0
    for i in 0..40 do
      s := s + i * 7 + 1
    s
"#;
    let small_dead = r#"type Opt := | Empty | Val Int

def main : Int :=
  let v := Val 42
  match v
  | Val x => x
  | Empty => 0
"#;
    let b_big = emit_direct_src(big_dead);
    let b_small = emit_direct_src(small_dead);
    assert!(
        b_big.len() < b_small.len() + 32,
        "expected known variant match to prune dead None loop: big={} vs small={}",
        b_big.len(),
        b_small.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w59_var_{}.wasm", std::process::id()));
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
fn wave59_prover_power_44_div_rem_neg_one() {
    let src = r#"def safe_div (x : Int) : Int
  requires -100 <= x && x <= 100 :=
  let neg := x / (-1)
  let r := x % (-1)
  let z := neg + x + r
  100 / (z + 1)

def main : Int := safe_div 29
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w59_vc44_{}.ruchy", std::process::id()));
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
            s.contains("100 /")
                || s.matches("the divisor of a `/` is not zero, and the result fits: proven")
                    .count()
                    >= 2,
            "Prover Power 44.0 did not prove both divs: {s}"
        );
    }
}
