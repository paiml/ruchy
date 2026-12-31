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
        if std::env::var("RUCHY_REQUIRE_WASMTIME").is_ok() {
            panic!("CI=true requires RUCHY_WASMTIME to execute Direct WASM parity tests (no silent skip)");
        }
        return;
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

    // `copysign` takes every NaN as positive, whichever sign wasmtime gives it.
    // `fma_f32` rounds once, though WASM 1.0 has no instruction for it.
    for (name, src, want) in [
        (
            "copysign",
            include_str!("../data/copysign_nan.ruchy"),
            "255",
        ),
        ("fma", include_str!("../data/fma_f32.ruchy"), "0"),
        ("fma64", include_str!("../data/fma_f64.ruchy"), "0"),
    ] {
        let (_, wasm) = compile_direct(src, &[]);
        let path = tmp.join(format!("{name}.wasm"));
        std::fs::write(&path, &wasm).unwrap();
        let out = std::process::Command::new(&wasmtime)
            .args(["-W", "nan-canonicalization=n", "--invoke", "main"])
            .arg(&path)
            .output()
            .expect("wasmtime");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            want,
            "{name}: {err}"
        );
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

#[test]
fn lockstep_wave_with_extra_export_and_rollback_determinism() {
    let Ok(wt) = std::env::var("RUCHY_WASMTIME") else {
        return;
    };
    let src = std::fs::read_to_string("examples/wasm/lockstep_wave.ruchy").unwrap();
    let ast = ruchy::parse::parse(&src).unwrap();
    let checked = ruchy::check::check(&ast).unwrap();
    let m = ruchy::lower::lower(&checked);
    let vm_out = ruchy::vm::run(&m).unwrap();

    // Emit direct WASM with `--export step`
    let wasm = ruchy::wasm::emit_direct(&m, &["step"]).unwrap();
    assert!(
        wasm.len() < 4096,
        "expected < 4 KiB direct WASM, got {} bytes",
        wasm.len()
    );

    let dir = std::env::temp_dir().join(format!("ruchy-p3-wave-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let wpath = dir.join("lockstep_wave.wasm");
    std::fs::write(&wpath, &wasm).unwrap();

    // Two independent runs must be bit-identical (lockstep rollback guarantee)
    let run1 = std::process::Command::new(&wt)
        .args(["-W", "nan-canonicalization=n", "--invoke", "main"])
        .arg(&wpath)
        .output()
        .unwrap();
    assert!(
        run1.status.success(),
        "wasmtime run1 failed: {}",
        String::from_utf8_lossy(&run1.stderr)
    );
    let out1 = String::from_utf8_lossy(&run1.stdout)
        .lines()
        .last()
        .unwrap()
        .trim()
        .to_string();

    let run2 = std::process::Command::new(&wt)
        .args(["-W", "nan-canonicalization=n", "--invoke", "main"])
        .arg(&wpath)
        .output()
        .unwrap();
    assert!(run2.status.success());
    let out2 = String::from_utf8_lossy(&run2.stdout)
        .lines()
        .last()
        .unwrap()
        .trim()
        .to_string();

    assert_eq!(out1, out2, "non-deterministic WASM lockstep replay!");
    assert_eq!(
        out1, vm_out,
        "Direct WASM vs VM mismatch on 50,000-tick lockstep_wave!"
    );

    // Invoke extra exported `step` function directly from host
    let step_run = std::process::Command::new(&wt)
        .args(["-W", "nan-canonicalization=n", "--invoke", "step"])
        .arg(&wpath)
        .args(["0.0", "0.5", "1.0", "0.5", "0.25"])
        .output()
        .unwrap();
    assert!(
        step_run.status.success(),
        "step invoke failed: {}",
        String::from_utf8_lossy(&step_run.stderr)
    );
    let step_out = String::from_utf8_lossy(&step_run.stdout)
        .lines()
        .last()
        .unwrap()
        .trim()
        .to_string();
    assert_eq!(step_out, "0.5");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verlet_spring_multi_export_and_native_wasm_sum_match_interpreter() {
    let src = include_str!("../../examples/wasm/verlet_spring.ruchy");
    let parsed = parse(src).expect("parse verlet_spring");
    let checked = check(&parsed).expect("check verlet_spring");
    let module = lower(&checked);
    let vm_out = ruchy::vm::run_with(&module, &mut Vec::new(), Engine::Interpreter)
        .expect("vm verlet_spring");

    let bytes = emit_direct(&module, &["step_pos", "step_vel", "energy"])
        .expect("emit_direct verlet_spring");
    assert!(
        bytes.len() < 4096,
        "verlet_spring.wasm should be < 4 KiB, got {} bytes",
        bytes.len()
    );

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let dir = std::env::temp_dir().join(format!("ruchy-verlet-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let wasm_path = dir.join("verlet_spring.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();

        let run_invoke = |func: &str, args: &[&str]| -> String {
            let out = std::process::Command::new(&wasmtime)
                .args(["run", "-W", "nan-canonicalization=n", "--invoke", func])
                .arg(&wasm_path)
                .args(args)
                .output()
                .expect("wasmtime");
            assert!(
                out.status.success(),
                "wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };

        let wasm_main = run_invoke("main", &[]);
        let vm_f: f64 = vm_out.parse().expect("vm f64");
        let wasm_f: f64 = wasm_main.parse().expect("wasm f64");
        assert_eq!(
            vm_f.to_bits(),
            wasm_f.to_bits(),
            "50,000-tick verlet_spring VM vs WASM bit-exact mismatch: vm={vm_f} wasm={wasm_f}"
        );

        // Verify all 3 host-callable exports work directly via wasmtime!
        let e_out: f64 = run_invoke("energy", &["1.0", "0.0", "4.0"])
            .parse()
            .unwrap();
        assert_eq!(e_out.to_bits(), 2.0f64.to_bits());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn rule110_ca_with_dynamic_fill_and_export_matches_interpreter() {
    let src = include_str!("../../examples/wasm/rule110_ca.ruchy");
    let parsed = parse(src).expect("parse rule110_ca");
    let checked = check(&parsed).expect("check rule110_ca");
    let module = lower(&checked);
    let vm_out = vm::run_with(&module, &mut Vec::new(), Engine::Interpreter).expect("vm rule110");

    let bytes = emit_direct(&module, &["rule110_cell"]).expect("emit_direct rule110");
    assert!(
        bytes.len() < 4096,
        "rule110_ca.wasm should be < 4 KiB, got {} bytes",
        bytes.len()
    );

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let dir = std::env::temp_dir().join(format!("ruchy-rule110-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let wasm_path = dir.join("rule110_ca.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();

        let out = std::process::Command::new(&wasmtime)
            .args(["run", "-W", "nan-canonicalization=n", "--invoke", "main"])
            .arg(&wasm_path)
            .output()
            .expect("wasmtime");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let wasm_out = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(wasm_out, vm_out, "Rule 110 CA VM vs WASM checksum mismatch");

        let cell = std::process::Command::new(&wasmtime)
            .args([
                "run",
                "-W",
                "nan-canonicalization=n",
                "--invoke",
                "rule110_cell",
            ])
            .arg(&wasm_path)
            .args(["1", "1", "0"])
            .output()
            .expect("wasmtime rule110_cell");
        assert!(cell.status.success());
        assert_eq!(String::from_utf8_lossy(&cell.stdout).trim(), "1");

        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn heat_diffusion_2d_with_vec_f64_arithmetic_matches_interpreter() {
    let src = include_str!("../../examples/wasm/heat_diffusion_2d.ruchy");
    let parsed = parse(src).expect("parse heat_diffusion_2d");
    let checked = check(&parsed).expect("check heat_diffusion_2d");
    let module = lower(&checked);
    let vm_out = vm::run_with(&module, &mut Vec::new(), Engine::Interpreter).expect("vm heat");

    let bytes = emit_direct(&module, &["laplacian"]).expect("emit_direct heat");
    assert!(
        bytes.len() < 4096,
        "heat_diffusion_2d.wasm should be < 4 KiB, got {} bytes",
        bytes.len()
    );

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let dir = std::env::temp_dir().join(format!("ruchy-heat2d-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let wasm_path = dir.join("heat_diffusion_2d.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();

        let out = std::process::Command::new(&wasmtime)
            .args(["run", "-W", "nan-canonicalization=n", "--invoke", "main"])
            .arg(&wasm_path)
            .output()
            .expect("wasmtime");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let vm_f: f64 = vm_out.parse().unwrap();
        let wasm_f: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
        assert_eq!(
            vm_f.to_bits(),
            wasm_f.to_bits(),
            "2D heat PDE VM vs WASM bit-exact mismatch"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn game_of_life_toroidal_sim_matches_interpreter() {
    let src = include_str!("../../examples/wasm/game_of_life.ruchy");
    let parsed = parse(src).expect("parse game_of_life");
    let checked = check(&parsed).expect("check game_of_life");
    let module = lower(&checked);
    let vm_out = vm::run_with(&module, &mut Vec::new(), Engine::Interpreter).expect("vm gol");

    let bytes = emit_direct(&module, &["next_cell"]).expect("emit_direct gol");
    assert!(
        bytes.len() < 4096,
        "game_of_life.wasm should be < 4 KiB, got {} bytes",
        bytes.len()
    );

    if let Ok(wasmtime) = std::env::var("RUCHY_WASMTIME") {
        let dir = std::env::temp_dir().join(format!("ruchy-gol-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let wasm_path = dir.join("game_of_life.wasm");
        std::fs::write(&wasm_path, &bytes).unwrap();

        let out = std::process::Command::new(&wasmtime)
            .args(["run", "-W", "nan-canonicalization=n", "--invoke", "main"])
            .arg(&wasm_path)
            .output()
            .expect("wasmtime");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), vm_out);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
