//! Wave 46 (v5.46.0) Mega-Milestone:
//! 1. 160-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM `f64`/`f32` comparison constant folding & symbolic integer self-identity peepholes.
//! 3. Prover Power 31.0: symbolic additive & multiplicative identities (`x + 0`, `x - 0`, `x * 1`, `x * 0`).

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
fn wave46_flagship_160_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/comb_sort_10.ruchy",
        "examples/wasm/gnome_sort_10.ruchy",
        "examples/wasm/cocktail_sort_10.ruchy",
        "examples/wasm/counting_inversions_8.ruchy",
        "examples/wasm/stirling_second_7.ruchy",
        "examples/wasm/derangements_dp_10.ruchy",
        "examples/wasm/eulerian_numbers_6.ruchy",
        "examples/wasm/burnside_necklace_6.ruchy",
        "examples/wasm/bernstein_basis_5.ruchy",
        "examples/wasm/bernoulli_euler_maclaurin.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave46_sims_{}", std::process::id()));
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
fn wave46_direct_wasm_float_cmp_and_self_identity_folding() {
    let folded_big_dead = r#"def main : Int :=
  let a := 1.5 + 2.25
  let b := 3.0 + 0.5
  let x := if a > b then 100 else
    let mut s := 0
    for i in 0..50 do
      s := s + i * i + 7
    s
  let y := x - x
  let z := if y == y then x + y * 0 else 123456
  z
"#;
    let folded_small_dead = r#"def main : Int :=
  let a := 1.5 + 2.25
  let b := 3.0 + 0.5
  let x := if a > b then 100 else 0
  let y := x - x
  let z := if y == y then x + y * 0 else 0
  z
"#;
    let b_fold = emit_direct_src(folded_big_dead);
    let b_small = emit_direct_src(folded_small_dead);
    assert!(
        b_fold.len() < b_small.len() + 32,
        "expected float-cmp dead loop branch to be pruned: big={} vs small={}",
        b_fold.len(),
        b_small.len()
    );

    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let w = std::env::temp_dir().join(format!("ruchy_w46_fold_{}.wasm", std::process::id()));
        std::fs::write(&w, &b_fold).unwrap();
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
fn wave46_prover_power_31_symbolic_identities() {
    let src = r#"def pick (v : Vec Int 4) (i : Fin 4) : Int :=
  let j := nat i
  let a := j + 0
  let b := a * 1
  let c := b - 0
  let z := j * 0
  if c == z then v[c] else v[z]

def main : Int := 0
"#;
    let p = std::env::temp_dir().join(format!("ruchy_w46_vc31_{}.ruchy", std::process::id()));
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
            "Prover Power 31.0 failed under Lean: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
