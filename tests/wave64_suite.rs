//! Wave 64 (v5.64.0 — 340-Flagship-Sim Milestone):
//! 1. 340-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM known-tuple & mismatched-variant structural `==`/`!=` constant folding
//!    (`fold_tuple_eq` + variant tag mismatch in `ConstEnv::fold_cmp_bin`).
//! 3. Prover Power 49.0 (`src/vc.rs`): mismatched `Val::Variant(ta, _)` vs `Val::Variant(tb, _)`
//!    `==`/`!=` folding in `vc::compared` so unreachable branches prove vacuously under Lean 4.15.0.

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
fn wave64_flagship_340_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/newton_sqrt_heron.ruchy",
        "examples/wasm/secant_root_cubic.ruchy",
        "examples/wasm/brent_bisect_poly.ruchy",
        "examples/wasm/halley_cubic_root.ruchy",
        "examples/wasm/chebyshev_eval_8.ruchy",
        "examples/wasm/lagrange_interp_5.ruchy",
        "examples/wasm/neville_interp_5.ruchy",
        "examples/wasm/romberg_quad_4.ruchy",
        "examples/wasm/gauss_legendre_4pt.ruchy",
        "examples/wasm/simpson_composite_16.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave64_sims_{}", std::process::id()));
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
fn wave64_direct_wasm_known_tuple_and_variant_eq_folding() {
    let folded_src = r#"
type Tag := | A Int | B Int
def main : Int :=
  let t1 := (10, 20)
  let t2 := (10, 20)
  let v1 := A 5
  let v2 := B 5
  let x := if t1 == t2 then 40 else 999
  let y := if v1 == v2 then 888 else 2
  x + y
"#;
    let dyn_src = r#"
type Tag := | A Int | B Int
def cmp (t1 : (Int, Int)) (t2 : (Int, Int)) (v1 : Tag) (v2 : Tag) : Int :=
  let x := if t1 == t2 then 40 else 999
  let y := if v1 == v2 then 888 else 2
  x + y
def main : Int :=
  cmp (10, 20) (10, 20) (A 5) (B 5)
"#;
    let ast = ruchy::parse::parse(folded_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let folded_wasm = emit_direct_src(folded_src);
    let dyn_wasm = emit_direct_src(dyn_src);
    assert!(folded_wasm.len() < 4096);
    assert!(
        folded_wasm.len() < dyn_wasm.len(),
        "expected folded tuple+variant eq wasm ({}) < dynamic ({})",
        folded_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w64_tv_{}.wasm", std::process::id()));
        std::fs::write(&wp, &folded_wasm).expect("write wasm");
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
fn wave64_prover_power_49_mismatched_variant_eq_vacuous() {
    let src = r#"
type Res := | Good Int | Bad Int
def safe_var (x : Int) : Int :=
  let a := Good x
  let b := Bad x
  if a == b then
    100 / 0
  else
    42

def main : Int := safe_var 9
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w64_vc_{}.ruchy", std::process::id()));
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
            "expected unreachable div-by-zero under mismatched variant == to prove vacuously:\n{stdout}"
        );
    }
}
