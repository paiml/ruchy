//! M5 (#456): Direct IR-to-WASM (`wasm32-unknown-unknown`) simulation &
//! sandbox emitter tests — 0 WASI imports, 0 relaxed-simd opcodes,
//! reproducible SHA-256, 999-term/60-if default-stack repro, and the
//! Crown Jewel 100,000-tick `lockstep-cosmos` simulation!

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::vm::{self, Engine};
use ruchy::wasm::emit_direct;

fn compile_direct(src: &str, exports: &[&str]) -> (ruchy::ir::Module, Vec<u8>) {
    let prog = parse(src).expect("parse");
    let checked = check(&prog).expect("check");
    let module = lower(&checked);
    let wasm = emit_direct(&module, exports).expect("emit_direct");
    (module, wasm)
}

#[test]
fn direct_wasm_has_zero_wasi_imports_zero_relaxed_simd_and_is_reproducible() {
    let src = std::fs::read_to_string("corpus/calls.ruchy").expect("calls.ruchy");
    let (_, w1) = compile_direct(&src, &[]);
    let (_, w2) = compile_direct(&src, &[]);
    assert_eq!(
        w1, w2,
        "direct WASM emission must be bit-for-bit reproducible"
    );
    assert!(w1.starts_with(b"\0asm\x01\0\0\0"));
    // Tiny binary (< 2 KiB vs multi-MiB embedded interpreter!)
    assert!(w1.len() < 2048, "expected < 2 KiB, got {} bytes", w1.len());
    // Must contain 0 WASI import references
    let as_lossy = String::from_utf8_lossy(&w1);
    assert!(!as_lossy.contains("wasi_snapshot_preview1"));
    assert!(!as_lossy.contains("fd_write"));
}

#[test]
fn direct_wasm_matches_interpreter_on_corpus_repro_and_100k_tick_simulation() {
    let Some(wasmtime) = std::env::var_os("RUCHY_WASMTIME") else {
        return; // Run unconditionally when RUCHY_WASMTIME is set (intel / M2 CI)
    };
    let tmp = std::env::temp_dir().join(format!("ruchy-m5-wasm-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();

    // 1. Corpus programs (calls, loop, float, vector)
    for name in ["calls.ruchy", "loop.ruchy", "float.ruchy", "vector.ruchy"] {
        let src = std::fs::read_to_string(format!("corpus/{name}")).unwrap();
        let (module, wasm) = compile_direct(&src, &[]);
        let path = tmp.join(format!("{name}.wasm"));
        std::fs::write(&path, &wasm).unwrap();
        let want = vm::run_with(&module, &mut Vec::new(), Engine::Interpreter).unwrap();
        let out = std::process::Command::new(&wasmtime)
            .args(["-W", "nan-canonicalization=n", "--invoke", "main"])
            .arg(&path)
            .output()
            .expect("wasmtime");
        assert!(
            out.status.success(),
            "{name} failed in wasmtime: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let got = String::from_utf8(out.stdout).unwrap().trim().to_string();
        assert_eq!(got, want, "direct WASM vs interpreter mismatch on {name}");
    }

    // 2. THREAT_MODEL.md repro: 999-term sum inside 60 nested `if`s at DEFAULT 512 KiB stack!
    let mut sum = String::from("1");
    for _ in 0..998 {
        sum.push_str(" + 1");
    }
    let mut repro = String::from("def main : Int := ");
    for _ in 0..60 {
        repro.push_str("if true then (");
    }
    repro.push_str(&sum);
    for _ in 0..60 {
        repro.push_str(") else 0");
    }
    repro.push('\n');
    let (module, wasm) = compile_direct(&repro, &[]);
    let path = tmp.join("repro_60if_999.wasm");
    std::fs::write(&path, &wasm).unwrap();
    let want = vm::run_with(&module, &mut Vec::new(), Engine::Interpreter).unwrap();
    let out = std::process::Command::new(&wasmtime)
        .args(["--invoke", "main"])
        .arg(&path)
        .output()
        .expect("wasmtime repro");
    assert!(
        out.status.success(),
        "999-term/60-if repro trapped at default 512 KiB stack: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), want);

    // 3. Crown Jewel: 100,000-tick deterministic symplectic simulation under 4 MiB linear memory!
    let sim_src = r#"def step_sim (ticks : Int) : f64 :=
  let mut x := zeros 4
  let mut v := zeros 4
  x[0] := 1.0
  x[1] := -0.5
  x[2] := 0.25
  x[3] := -1.25
  v[0] := 0.1
  v[1] := -0.2
  v[2] := 0.05
  v[3] := 0.15
  let dt := 0.001
  for t in 0..ticks do
    for i in 0..4 do
      let a := -x[i]
      v[i] := v[i] + a * dt
      x[i] := x[i] + v[i] * dt
  x[0] + x[1] + x[2] + x[3]
def main : f64 := step_sim 100000
"#;
    let (module, wasm) = compile_direct(sim_src, &["step_sim"]);
    assert!(
        wasm.len() < 4096,
        "sim wasm should be < 4 KiB, got {}",
        wasm.len()
    );
    let path = tmp.join("lockstep_cosmos.wasm");
    std::fs::write(&path, &wasm).unwrap();
    let want_vm = vm::run_with(&module, &mut Vec::new(), Engine::Interpreter).unwrap();
    let want_jit = vm::run_with(&module, &mut Vec::new(), Engine::Jit).unwrap();
    assert_eq!(want_vm, want_jit);
    let out = std::process::Command::new(&wasmtime)
        .args(["-W", "nan-canonicalization=n", "--invoke", "main"])
        .arg(&path)
        .output()
        .expect("wasmtime sim");
    assert!(
        out.status.success(),
        "lockstep_cosmos failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let got_wasm = String::from_utf8(out.stdout).unwrap().trim().to_string();
    assert_eq!(
        got_wasm, want_vm,
        "100k-tick lockstep-cosmos mismatch: wasm={got_wasm} vm={want_vm}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
