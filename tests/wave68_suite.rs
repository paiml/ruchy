//! Wave 68 (v5.68.0 — 380-Flagship-Sim Milestone):
//! 1. 380-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM bit-exact redundant `Op::Const` overwrite elision (`src/wasm/emit.rs`).
//! 3. Prover Power 53.0 (`src/vc.rs`): `strip_neg` + `x + (-y) -> x - y` / `x - (-y) -> x + y`
//!    normalization & inverse cancellation `(x + k) + (-k) == x` and `(x - k) - (-k) == x`.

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
fn wave68_flagship_380_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/planar_2link_fk.ruchy",
        "examples/wasm/planar_2link_ik.ruchy",
        "examples/wasm/snell_ray_refract.ruchy",
        "examples/wasm/thin_lens_abcd.ruchy",
        "examples/wasm/kepler_eccentric.ruchy",
        "examples/wasm/hohmann_transfer.ruchy",
        "examples/wasm/two_body_verlet_2d.ruchy",
        "examples/wasm/rocket_tsiolkovsky.ruchy",
        "examples/wasm/projectile_drag_rk2.ruchy",
        "examples/wasm/buoyancy_sub_rk2.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave68_sims_{}", std::process::id()));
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
fn wave68_direct_wasm_redundant_const_elision() {
    let opt_src = r#"
def main : Int :=
  let mut x := 42
  x := 42
  x := 42
  x
"#;
    let diff_src = r#"
def main : Int :=
  let mut x := 10
  x := 20
  x := 42
  x
"#;
    let ast = ruchy::parse::parse(opt_src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "42");

    let opt_wasm = emit_direct_src(opt_src);
    let diff_wasm = emit_direct_src(diff_src);
    assert!(opt_wasm.len() < 4096);
    assert!(
        opt_wasm.len() < diff_wasm.len(),
        "expected redundant-const elided wasm ({}) < distinct-const ({})",
        opt_wasm.len(),
        diff_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w68_c_{}.wasm", std::process::id()));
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
fn wave68_prover_power_53_add_sub_neg_normalization() {
    let src = r#"
def safe_neg_cancel (x : Int) (k : Int) : Int
  requires x > 0 && x < 1000 && k > 0 && k < 1000 :=
  let nk := -k
  let a := (x + k) + nk
  let b := (x - k) - nk
  1000 / (a + b)

def main : Int := safe_neg_cancel 10 7
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "50");

    let goals = ruchy::vc::goals_in_module(&module.fns[0], &module);
    let last_states = goals.last().and_then(|g| g.states.as_deref()).unwrap_or("");
    assert!(
        last_states.contains("(v0 * (2 : Int))") || last_states.contains("(v0 + v0)"),
        "expected (x+k)+(-k) and (x-k)-(-k) to both cancel to v0, got:\n{last_states}"
    );
    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w68_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 53.0 should prove all obligations:\n{stdout}"
        );
    }
}
