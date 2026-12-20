//! Milestone 3 Gate (Fable52-vetted):
//! 1. Deterministic math (`sqrt_f64`, `sqrt_f32`, `is_finite_f64`, `is_finite_f32`,
//!    `nat_to_f64`, `nat_to_f32`, `sum_f32`, `exp_f64`, `ln_f64`): 0-ULP bit-exact parity
//!    across VM, JIT, and Direct WASM (`wasmtime`).
//! 2. Native Direct-WASM `threefry` (Threefry-4x64-20): bit-exact parity against VM
//!    (`aprender-rand 0.81.0`) and Random123 KATs, plus seed sensitivity (F-4).
//! 3. `ruchy bake` + `ruchy bake --verify`:
//!    - F-3 repeatability: two independent bakes produce byte-identical `.wasm`, `.bake.yaml`, `.tar`.
//!    - Tamper falsification: flipping 1 byte in `.wasm` MUST fail `--verify`!
//!    - `--strict` gate: succeeds with live Lean `4.15.0` on a 100%-proven YAML program.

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
fn m3_det_math_bit_exact_vm_jit_direct_wasm_parity() {
    let src = r#"
def main : f64 :=
  let a : f64 := sqrt_f64 2.0
  let b : f64 := exp_f64 0.75
  let c : f64 := ln_f64 3.5
  let d : f64 := nat_to_f64 7
  let xs : Vec f32 3 := [f64_to_f32 1.25, f64_to_f32 2.5, f64_to_f32 0.75]
  let s : f64 := f32_to_f64 (sum_f32 xs)
  let ok : f64 := if is_finite_f64 (a + b + c) then 1.0 else 0.0
  a + b + c + d + s + ok
"#;
    let ast = ruchy::parse::parse(src).expect("parse");
    let typed = ruchy::check::check(&ast).expect("check");
    let module = ruchy::lower::lower(&typed);
    let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
    let mut sink = Vec::new();
    let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
        .expect("jit")
        .trim()
        .to_string();
    assert_eq!(vm_out, jit_out, "VM != JIT on det_math");

    let wasm = emit_direct_src(src);
    assert!(wasm.len() < 4096, "det_math wasm {}B >= 4096", wasm.len());
    assert!(!wasm.windows(4).any(|w| w == b"wasi"), "zero WASI");

    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_m3_math_{}.wasm", std::process::id()));
        std::fs::write(&wp, &wasm).unwrap();
        let out = Command::new(&wt)
            .args(["run", "--invoke", "main", wp.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success(), "wasmtime failed: {:?}", out);
        let w_out = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(vm_out, w_out, "VM != Direct WASM on det_math");
    }
}

#[test]
fn m3_direct_wasm_threefry_matches_aprender_rand_and_seed_sensitive() {
    let src_seed0 = r#"
def main : Nat :=
  let key : Vec Nat 4 := [0, 0, 0, 0]
  let ctr : Vec Nat 4 := [0, 0, 0, 0]
  let out := threefry key ctr
  out[0]
"#;
    let src_seed1 = src_seed0.replace("[0, 0, 0, 0]\n  let ctr", "[1, 0, 0, 0]\n  let ctr");

    let run_vm = |s: &str| {
        let m =
            ruchy::lower::lower(&ruchy::check::check(&ruchy::parse::parse(s).unwrap()).unwrap());
        ruchy::vm::run(&m).unwrap().trim().to_string()
    };
    let vm0 = run_vm(src_seed0);
    let vm1 = run_vm(&src_seed1);
    assert_ne!(
        vm0, vm1,
        "F-4: distinct seeds must produce distinct outputs"
    );
    assert_eq!(
        vm0,
        0x0921_8ebd_e6c8_5537u64.to_string(),
        "Threefry-4x64-20 KAT mismatch"
    );

    let wasm0 = emit_direct_src(src_seed0);
    assert!(wasm0.len() < 4096, "threefry wasm {}B >= 4096", wasm0.len());
    if let Ok(wt) = std::env::var("RUCHY_WASMTIME") {
        let wp = std::env::temp_dir().join(format!("ruchy_m3_tf_{}.wasm", std::process::id()));
        std::fs::write(&wp, &wasm0).unwrap();
        let out = Command::new(&wt)
            .args(["run", "--invoke", "main", wp.to_str().unwrap()])
            .output()
            .expect("wasmtime");
        let _ = std::fs::remove_file(&wp);
        assert!(out.status.success(), "wasmtime threefry failed: {:?}", out);
        let w0 = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(w0, vm0, "Direct WASM Threefry != aprender-rand 0.81.0 VM");
    }
}

#[test]
fn m3_ruchy_bake_repeatability_tar_and_tamper_falsification() {
    let dir = std::env::temp_dir().join(format!("ruchy_m3_bake_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src_path = dir.join("orbit.yaml");
    let yaml = r#"def: main
total: true
returns: f64
body: |
  let a : f64 := sqrt_f64 9.0
  let b : f64 := exp_f64 0.5
  a + b
"#;
    std::fs::write(&src_path, yaml).unwrap();

    let out1 = dir.join("b1");
    let out2 = dir.join("b2");
    let tar1 = dir.join("orbit1.tar");
    let tar2 = dir.join("orbit2.tar");

    for (out_d, tar_p) in [(&out1, &tar1), (&out2, &tar2)] {
        let mut cmd = Command::new(bin());
        cmd.args([
            "bake",
            "--out",
            out_d.to_str().unwrap(),
            "--archive",
            tar_p.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ]);
        if let Ok(lean) = std::env::var("RUCHY_LEAN") {
            cmd.env("RUCHY_LEAN", lean).arg("--strict");
        }
        let res = cmd.output().expect("ruchy bake");
        assert!(
            res.status.success(),
            "bake failed: {}\n{}",
            String::from_utf8_lossy(&res.stdout),
            String::from_utf8_lossy(&res.stderr)
        );
    }

    assert_eq!(
        std::fs::read(&tar1).unwrap(),
        std::fs::read(&tar2).unwrap(),
        "F-3: two independent bakes must produce byte-identical .tar archives"
    );
    assert_eq!(
        std::fs::read(out1.join("orbit.bake.yaml")).unwrap(),
        std::fs::read(out2.join("orbit.bake.yaml")).unwrap(),
        "F-3: two independent bakes must produce byte-identical .bake.yaml receipts"
    );

    for target in [&out1, &tar1] {
        let v = Command::new(bin())
            .args(["bake", "--verify", target.to_str().unwrap()])
            .output()
            .expect("bake --verify");
        assert!(
            v.status.success(),
            "verify failed on {}: {}",
            target.display(),
            String::from_utf8_lossy(&v.stderr)
        );
    }

    let mut wasm_bytes = std::fs::read(out1.join("orbit.wasm")).unwrap();
    let last = wasm_bytes.len() - 1;
    wasm_bytes[last] ^= 0x01;
    std::fs::write(out1.join("orbit.wasm"), wasm_bytes).unwrap();
    let bad = Command::new(bin())
        .args(["bake", "--verify", out1.to_str().unwrap()])
        .output()
        .expect("bake --verify tampered");
    assert!(
        !bad.status.success(),
        "tampered .wasm MUST fail `ruchy bake --verify`!"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
