//! Wave 66 (v5.66.0 — 360-Flagship-Sim Milestone):
//! 1. 360-Flagship-Sim Milestone: 10 new < 4 KiB zero-WASI Direct-WASM sims (4-way parity).
//! 2. Direct WASM symbolic `lo == hi` zero-trip `Op::For` elision + bit-exact `Op::SetIndex`
//!    no-op elision when writing the same constant bit pattern already stored at `a[i]`.
//! 3. Prover Power 51.0 (`src/vc.rs`): symbolic zero-trip `Op::For` (`l.text == h.text`) in
//!    `vc::counted`, preserving exact pre-loop state & facts for any symbolic `n`.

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
fn wave66_flagship_360_sims_4way_and_under_4kib() {
    let wasmtime = std::env::var("RUCHY_WASMTIME").ok();
    let sims = [
        "examples/wasm/shoelace_polygon_area.ruchy",
        "examples/wasm/convex_hull_graham_8.ruchy",
        "examples/wasm/point_in_poly_ray.ruchy",
        "examples/wasm/closest_pair_8pts.ruchy",
        "examples/wasm/line_seg_intersect_6.ruchy",
        "examples/wasm/hermite_cubic_spline.ruchy",
        "examples/wasm/catmull_rom_spline.ruchy",
        "examples/wasm/fir_lowpass_16.ruchy",
        "examples/wasm/iir_biquad_16.ruchy",
        "examples/wasm/goertzel_dft_bin.ruchy",
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy_wave66_sims_{}", std::process::id()));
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
fn wave66_direct_wasm_symbolic_zero_trip_for_and_noop_setindex() {
    let opt_src = r#"
def calc (n : Int) : Int :=
  let mut v := fill 8 5
  v[2] := 5
  v[4] := 5
  for _i in n..n do
    v[0] := 99
  v[2] + v[4] + n
def main : Int := calc 32
"#;
    let dyn_src = r#"
def calc (n : Int) (m : Int) (x : Int) : Int :=
  let mut v := fill 8 5
  v[2] := x
  v[4] := x
  for _i in n..m do
    v[0] := 99
  v[2] + v[4] + n
def main : Int := calc 32 32 5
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
        "expected elided symbolic zero-trip + noop SetIndex wasm ({}) < dynamic ({})",
        opt_wasm.len(),
        dyn_wasm.len()
    );
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_w66_zt_{}.wasm", std::process::id()));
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
fn wave66_prover_power_51_symbolic_zero_trip_for() {
    let src = r#"
def safe_sym_zero (n : Int) : Int :=
  let mut d := 5
  for _i in n..n do
    d := 0
  100 / d

def main : Int := safe_sym_zero 17
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    assert_eq!(ruchy::vm::run(&module).expect("vm").trim(), "20");

    if let Ok(lean) = std::env::var("RUCHY_LEAN") {
        let tmp = std::env::temp_dir().join(format!("ruchy_w66_vc_{}.ruchy", std::process::id()));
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
            "Prover Power 51.0 should preserve d == 5 across symbolic zero-trip n..n:\n{stdout}"
        );
    }
}
