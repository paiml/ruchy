//! SESQUIMILLENNIAL 1,500-FLAGSHIP-SIM MILESTONE + 150 PURE-YAML MODULES + `ruchy run --policy` (v5.190.0).

use std::path::Path;
use std::process::Command;

const SIMS_F64: [&str; 51] = [
    "sesqui_f64_osc_01.ruchy",
    "sesqui_f64_osc_02.ruchy",
    "sesqui_f64_osc_03.ruchy",
    "sesqui_f64_osc_04.ruchy",
    "sesqui_f64_osc_05.ruchy",
    "sesqui_f64_osc_06.ruchy",
    "sesqui_f64_osc_07.ruchy",
    "sesqui_f64_osc_08.ruchy",
    "sesqui_f64_osc_09.ruchy",
    "sesqui_f64_osc_10.ruchy",
    "sesqui_f64_osc_11.ruchy",
    "sesqui_f64_osc_12.ruchy",
    "sesqui_f64_osc_13.ruchy",
    "sesqui_f64_osc_14.ruchy",
    "sesqui_f64_osc_15.ruchy",
    "sesqui_f64_osc_16.ruchy",
    "sesqui_f64_osc_17.ruchy",
    "sesqui_f64_osc_18.ruchy",
    "sesqui_f64_osc_19.ruchy",
    "sesqui_f64_osc_20.ruchy",
    "sesqui_f64_osc_21.ruchy",
    "sesqui_f64_osc_22.ruchy",
    "sesqui_f64_osc_23.ruchy",
    "sesqui_f64_osc_24.ruchy",
    "sesqui_f64_osc_25.ruchy",
    "sesqui_f64_osc_26.ruchy",
    "sesqui_f64_osc_27.ruchy",
    "sesqui_f64_osc_28.ruchy",
    "sesqui_f64_osc_29.ruchy",
    "sesqui_f64_osc_30.ruchy",
    "sesqui_f64_osc_31.ruchy",
    "sesqui_f64_osc_32.ruchy",
    "sesqui_f64_osc_33.ruchy",
    "sesqui_f64_osc_34.ruchy",
    "sesqui_f64_osc_35.ruchy",
    "sesqui_f64_osc_36.ruchy",
    "sesqui_f64_osc_37.ruchy",
    "sesqui_f64_osc_38.ruchy",
    "sesqui_f64_osc_39.ruchy",
    "sesqui_f64_osc_40.ruchy",
    "sesqui_f64_osc_41.ruchy",
    "sesqui_f64_osc_42.ruchy",
    "sesqui_f64_osc_43.ruchy",
    "sesqui_f64_osc_44.ruchy",
    "sesqui_f64_osc_45.ruchy",
    "sesqui_f64_osc_46.ruchy",
    "sesqui_f64_osc_47.ruchy",
    "sesqui_f64_osc_48.ruchy",
    "sesqui_f64_osc_49.ruchy",
    "sesqui_f64_osc_50.ruchy",
    "sesquimillennial_1500_sovereign.ruchy",
];

const SIMS_F32: [&str; 49] = [
    "sesqui_f32_blend_01.ruchy",
    "sesqui_f32_blend_02.ruchy",
    "sesqui_f32_blend_03.ruchy",
    "sesqui_f32_blend_04.ruchy",
    "sesqui_f32_blend_05.ruchy",
    "sesqui_f32_blend_06.ruchy",
    "sesqui_f32_blend_07.ruchy",
    "sesqui_f32_blend_08.ruchy",
    "sesqui_f32_blend_09.ruchy",
    "sesqui_f32_blend_10.ruchy",
    "sesqui_f32_blend_11.ruchy",
    "sesqui_f32_blend_12.ruchy",
    "sesqui_f32_blend_13.ruchy",
    "sesqui_f32_blend_14.ruchy",
    "sesqui_f32_blend_15.ruchy",
    "sesqui_f32_blend_16.ruchy",
    "sesqui_f32_blend_17.ruchy",
    "sesqui_f32_blend_18.ruchy",
    "sesqui_f32_blend_19.ruchy",
    "sesqui_f32_blend_20.ruchy",
    "sesqui_f32_blend_21.ruchy",
    "sesqui_f32_blend_22.ruchy",
    "sesqui_f32_blend_23.ruchy",
    "sesqui_f32_blend_24.ruchy",
    "sesqui_f32_blend_25.ruchy",
    "sesqui_f32_blend_26.ruchy",
    "sesqui_f32_blend_27.ruchy",
    "sesqui_f32_blend_28.ruchy",
    "sesqui_f32_blend_29.ruchy",
    "sesqui_f32_blend_30.ruchy",
    "sesqui_f32_blend_31.ruchy",
    "sesqui_f32_blend_32.ruchy",
    "sesqui_f32_blend_33.ruchy",
    "sesqui_f32_blend_34.ruchy",
    "sesqui_f32_blend_35.ruchy",
    "sesqui_f32_blend_36.ruchy",
    "sesqui_f32_blend_37.ruchy",
    "sesqui_f32_blend_38.ruchy",
    "sesqui_f32_blend_39.ruchy",
    "sesqui_f32_blend_40.ruchy",
    "sesqui_f32_blend_41.ruchy",
    "sesqui_f32_blend_42.ruchy",
    "sesqui_f32_blend_43.ruchy",
    "sesqui_f32_blend_44.ruchy",
    "sesqui_f32_blend_45.ruchy",
    "sesqui_f32_blend_46.ruchy",
    "sesqui_f32_blend_47.ruchy",
    "sesqui_f32_blend_48.ruchy",
    "sesqui_f32_blend_49.ruchy",
];

const YAMLS: [&str; 10] = [
    "game_spring_damp_01.yaml",
    "game_spring_damp_02.yaml",
    "game_spring_damp_03.yaml",
    "game_spring_damp_04.yaml",
    "game_spring_damp_05.yaml",
    "ml_quant_scale_01.yaml",
    "ml_quant_scale_02.yaml",
    "ml_quant_scale_03.yaml",
    "ml_quant_scale_04.yaml",
    "ml_quant_scale_05.yaml",
];

fn wasmtime_bin() -> Option<String> {
    if let Ok(p) = std::env::var("RUCHY_WASMTIME") {
        if !p.is_empty() && Path::new(&p).exists() {
            return Some(p);
        }
    }
    for cand in ["wasmtime", "/tmp/wasmtime-51.0.2/wasmtime"] {
        if Command::new(cand)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return Some(cand.to_string());
        }
    }
    None
}

#[test]
fn wave190_run_with_policy_end_to_end_and_tamper_rejection() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w190-pol-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let apr = root.join("sovereign.apr");

    // 1. Train a real signed .apr policy
    let tr = Command::new(bin)
        .args(["policy", "--train"])
        .arg(&apr)
        .arg("examples/wasm/sesquimillennial_1500_sovereign.ruchy")
        .output()
        .expect("train");
    assert!(
        tr.status.success(),
        "train failed: {}",
        String::from_utf8_lossy(&tr.stderr)
    );

    // 2. Run with --policy and verify exact parity with --engine vm
    let vm_run = Command::new(bin)
        .args([
            "run",
            "--engine",
            "vm",
            "examples/wasm/sesquimillennial_1500_sovereign.ruchy",
        ])
        .output()
        .expect("run vm");
    let pol_run = Command::new(bin)
        .args(["run", "--policy"])
        .arg(&apr)
        .arg("examples/wasm/sesquimillennial_1500_sovereign.ruchy")
        .output()
        .expect("run --policy");
    assert!(
        pol_run.status.success(),
        "run --policy failed: {}",
        String::from_utf8_lossy(&pol_run.stderr)
    );
    assert_eq!(
        vm_run.stdout, pol_run.stdout,
        "run --policy output != vm output"
    );

    // 3. Also works on pure-YAML modules!
    let yaml_run = Command::new(bin)
        .args(["run", "--policy"])
        .arg(&apr)
        .arg("examples/yaml/game_spring_damp_01.yaml")
        .output()
        .expect("run --policy yaml");
    assert!(yaml_run.status.success(), "run --policy yaml failed");

    // 4. 1-byte tampered .apr must be refused by `ruchy run --policy`
    let mut bytes = std::fs::read(&apr).expect("read apr");
    bytes[0] ^= 0x01;
    std::fs::write(&apr, &bytes).expect("tamper apr");
    let bad = Command::new(bin)
        .args(["run", "--policy"])
        .arg(&apr)
        .arg("examples/wasm/sesquimillennial_1500_sovereign.ruchy")
        .output()
        .expect("run --policy tampered");
    assert!(
        !bad.status.success(),
        "tampered .apr must be rejected by run --policy"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave190_sesquimillennial_100_sims_and_10_yaml_modules() {
    let wt = wasmtime_bin();
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let dir = std::env::temp_dir().join(format!("ruchy-w190-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");

    for name in SIMS_F64 {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path).expect("read sim");
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("{name}: parse: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{name}: check: {e}"));
        let module = ruchy::lower::lower(&typed);
        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("{name}: vm: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("{name}: jit: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("{name}: wasm: {e}"));
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(out.status.success(), "{name}: wasmtime failed");
            let w_val: f64 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("f64");
            let vm_val: f64 = vm_out.parse().expect("f64");
            assert_eq!(vm_val.to_bits(), w_val.to_bits(), "{name}: VM != WASM");
        }
    }
    for name in SIMS_F32 {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path).expect("read sim");
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("{name}: parse: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{name}: check: {e}"));
        let module = ruchy::lower::lower(&typed);
        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("{name}: vm: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("{name}: jit: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("{name}: wasm: {e}"));
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wf)
                .output()
                .expect("wasmtime");
            assert!(out.status.success(), "{name}: wasmtime failed");
            let w_val: f32 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("f32");
            let vm_val: f32 = vm_out.parse().expect("f32");
            assert_eq!(vm_val.to_bits(), w_val.to_bits(), "{name}: VM != WASM");
        }
    }

    let src_dir = dir.join("yaml_src");
    let out_dir = dir.join("yaml_out");
    std::fs::create_dir_all(&src_dir).expect("mkdir yaml_src");
    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(bk.status.success(), "bake --dir failed");
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify-dir");
    assert!(bv.status.success(), "verify-dir failed");

    let _ = std::fs::remove_dir_all(&dir);
}
