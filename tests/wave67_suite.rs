//! Wave 67 (v5.67.0 — 370-Flagship-Sim Milestone):
//! 1. 370-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM bit-exact `Op::SetField` no-op elision when writing the same constant bit
//!    pattern already stored at field `idx`.
//! 3. Prover Power 52.0 (`src/vc.rs`): exact `(q * k) / k == q` and `(q * k) % k == 0`
//!    (and `(k * q)`) cancellation in `vc::divided`.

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
fn wave67_flagship_370_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/crc16_ccitt_8byte.ruchy",
        "examples/wasm/adler32_checksum.ruchy",
        "examples/wasm/fletcher16_stream.ruchy",
        "examples/wasm/hamming_7_4_ecc.ruchy",
        "examples/wasm/xtea_block_cipher.ruchy",
        "examples/wasm/miller_rabin_small.ruchy",
        "examples/wasm/pollard_rho_factor.ruchy",
        "examples/wasm/ext_gcd_bezout_pairs.ruchy",
        "examples/wasm/pell_convergent_sqrt3.ruchy",
        "examples/wasm/jacobi_symbol_grid.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave67_sims_{}", std::process::id()));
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
        assert_eq!(
            String::from_utf8_lossy(&jit.stdout),
            String::from_utf8_lossy(&vm.stdout),
            "JIT != VM on {path}"
        );
        if let Some(ref wt) = wasmtime {
            let wp = tmp.join(format!(
                "{}.wasm",
                Path::new(path).file_stem().unwrap().to_string_lossy()
            ));
            std::fs::write(&wp, &wasm).expect("write wasm");
            let out = Command::new(wt)
                .args(["--invoke", "main"])
                .arg(&wp)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "wasmtime failed on {path}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let vm_s = String::from_utf8_lossy(&vm.stdout).trim().to_string();
            let wt_s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            assert_eq!(wt_s, vm_s, "WASM != VM on {path}");
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn wave67_direct_wasm_noop_setfield_elision() {
    let opt_src = r#"
type Pair := { a : Int, b : Int }
def calc (x : Int) : Int :=
  let mut p : Pair := { a := 10, b := 32 }
  p.a := 10
  p.b := 32
  p.a + p.b + x
def main : Int := calc 0
"#;
    let dyn_src = r#"
type Pair := { a : Int, b : Int }
def calc (x : Int) (y : Int) (z : Int) : Int :=
  let mut p : Pair := { a := 10, b := 32 }
  p.a := y
  p.b := z
  p.a + p.b + x
def main : Int := calc 0 10 32
"#;
    let ast = ruchy::parse::parse(opt_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = emit_direct_src(opt_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < dyn_wasm.len(),
        "expected noop SetField elided wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w67_sf_{}.wasm", std::process::id()));
        std::fs::write(&wp, &opt_wasm).expect("write wasm");
        let out = Command::new(wt)
            .args(["--invoke", "main"])
            .arg(&wp)
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "42");
    }
}

#[test]
fn wave67_prover_power_52_mul_div_rem_cancellation() {
    let src = r#"
def safe_scale (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let p := x * 7
  let q := p / 7
  let r := p % 7
  1000 / (q + r)

def main : Int := safe_scale 10
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "100");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w67_vc_{}.ruchy", std::process::id()));
        std::fs::write(&tmp, src).expect("write");
        let out = Command::new(bin())
            .env("RUCHY_LEAN", &lean)
            .args(["prove", tmp.to_str().unwrap()])
            .output()
            .expect("prove");
        let _ = std::fs::remove_file(&tmp);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && !stdout.contains("unproven") && !stdout.contains("0 proven"),
            "Prover Power 52.0 should cancel (x * 7) / 7 == x and (x * 7) % 7 == 0:\n{stdout}"
        );
    }
}
