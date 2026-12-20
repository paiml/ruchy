//! Wave 73 (v5.73.0 — 430-Flagship-Sim Milestone):
//! 1. 430-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (421..=430, 4-way parity).
//! 2. Direct WASM unified loop-free unrolled `zeros(1..=4)` & `fill(1..=4)` fast-path (`src/wasm/prim_ops.rs`).
//! 3. Prover Power 58.0 (`src/vc.rs`): exact `(-x) / x == -1`, `x / (-x) == -1`, and
//!    `(-(q * k)) / k == -q` / `(-(q * k)) % k == 0` in `vc::divided`.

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
fn wave73_flagship_430_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/quat_slerp_norm.ruchy",
        "examples/wasm/rodrigues_rot_3d.ruchy",
        "examples/wasm/phong_brdf_shade.ruchy",
        "examples/wasm/sdf_torus_march.ruchy",
        "examples/wasm/barycentric_tri.ruchy",
        "examples/wasm/aabb_ray_slab.ruchy",
        "examples/wasm/rgb_to_hsv_luma.ruchy",
        "examples/wasm/catmull_clark_1d.ruchy",
        "examples/wasm/bilateral_1d_8.ruchy",
        "examples/wasm/sobel_edge_4x4.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave73_sims_{}", std::process::id()));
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
fn wave73_direct_wasm_unrolled_zeros_fill_4_fast_path() {
    let opt_src = r#"
def main : Int :=
  let a := zeros 4
  let b := fill 4 10
  b[0] + b[1] + b[2] + b[3] + (if a[3] == 0.0 then 2 else 0)
"#;
    let dyn_src = r#"
def mk (n : Nat) : Int :=
  let a := zeros n
  let b := fill n 10
  b[0] + b[1] + b[2] + b[3] + (if a[3] == 0.0 then 2 else 0)
def main : Int := mk 4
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
        "expected unrolled zeros/fill 4 wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w73_z4_{}.wasm", std::process::id()));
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
fn wave73_prover_power_58_neg_self_and_neg_mul_div_cancellation() {
    let src = r#"
def safe_neg_div (x : Int) : Int
  requires x > 0 && x < 1000 :=
  let m1 := (-x) / x
  let r1 := (-x) % x
  let m2 := x / (-x)
  let q := (-(x * 5)) / 5
  1000 / (m1 + m2 + r1 + q)

def main : Int := safe_neg_div 10
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "-83");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w73_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 58.0 should prove all obligations:\n{stdout}"
        );
    }
}
