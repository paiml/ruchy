//! Wave 210 Suite (v5.210.0): `policy::cli` refactor, 225 pure-YAML modules & 1,750 flagship sims.

use std::path::Path;
use std::process::Command;

const SIMS_F64: [&str; 76] = [
    "septendecuple_1750_apex.ruchy",
    "w210_f64_sci_01.ruchy",
    "w210_f64_sci_02.ruchy",
    "w210_f64_sci_03.ruchy",
    "w210_f64_sci_04.ruchy",
    "w210_f64_sci_05.ruchy",
    "w210_f64_sci_06.ruchy",
    "w210_f64_sci_07.ruchy",
    "w210_f64_sci_08.ruchy",
    "w210_f64_sci_09.ruchy",
    "w210_f64_sci_10.ruchy",
    "w210_f64_sci_11.ruchy",
    "w210_f64_sci_12.ruchy",
    "w210_f64_sci_13.ruchy",
    "w210_f64_sci_14.ruchy",
    "w210_f64_sci_15.ruchy",
    "w210_f64_sci_16.ruchy",
    "w210_f64_sci_17.ruchy",
    "w210_f64_sci_18.ruchy",
    "w210_f64_sci_19.ruchy",
    "w210_f64_sci_20.ruchy",
    "w210_f64_sci_21.ruchy",
    "w210_f64_sci_22.ruchy",
    "w210_f64_sci_23.ruchy",
    "w210_f64_sci_24.ruchy",
    "w210_f64_sci_25.ruchy",
    "w210_f64_sci_26.ruchy",
    "w210_f64_sci_27.ruchy",
    "w210_f64_sci_28.ruchy",
    "w210_f64_sci_29.ruchy",
    "w210_f64_sci_30.ruchy",
    "w210_f64_sci_31.ruchy",
    "w210_f64_sci_32.ruchy",
    "w210_f64_sci_33.ruchy",
    "w210_f64_sci_34.ruchy",
    "w210_f64_sci_35.ruchy",
    "w210_f64_sci_36.ruchy",
    "w210_f64_sci_37.ruchy",
    "w210_f64_sci_38.ruchy",
    "w210_f64_sci_39.ruchy",
    "w210_f64_sci_40.ruchy",
    "w210_f64_sci_41.ruchy",
    "w210_f64_sci_42.ruchy",
    "w210_f64_sci_43.ruchy",
    "w210_f64_sci_44.ruchy",
    "w210_f64_sci_45.ruchy",
    "w210_f64_sci_46.ruchy",
    "w210_f64_sci_47.ruchy",
    "w210_f64_sci_48.ruchy",
    "w210_f64_sci_49.ruchy",
    "w210_f64_sci_50.ruchy",
    "w210_f64_sci_51.ruchy",
    "w210_f64_sci_52.ruchy",
    "w210_f64_sci_53.ruchy",
    "w210_f64_sci_54.ruchy",
    "w210_f64_sci_55.ruchy",
    "w210_f64_sci_56.ruchy",
    "w210_f64_sci_57.ruchy",
    "w210_f64_sci_58.ruchy",
    "w210_f64_sci_59.ruchy",
    "w210_f64_sci_60.ruchy",
    "w210_f64_sci_61.ruchy",
    "w210_f64_sci_62.ruchy",
    "w210_f64_sci_63.ruchy",
    "w210_f64_sci_64.ruchy",
    "w210_f64_sci_65.ruchy",
    "w210_f64_sci_66.ruchy",
    "w210_f64_sci_67.ruchy",
    "w210_f64_sci_68.ruchy",
    "w210_f64_sci_69.ruchy",
    "w210_f64_sci_70.ruchy",
    "w210_f64_sci_71.ruchy",
    "w210_f64_sci_72.ruchy",
    "w210_f64_sci_73.ruchy",
    "w210_f64_sci_74.ruchy",
    "w210_f64_sci_75.ruchy",
];

const SIMS_F32: [&str; 74] = [
    "w210_f32_gfx_01.ruchy",
    "w210_f32_gfx_02.ruchy",
    "w210_f32_gfx_03.ruchy",
    "w210_f32_gfx_04.ruchy",
    "w210_f32_gfx_05.ruchy",
    "w210_f32_gfx_06.ruchy",
    "w210_f32_gfx_07.ruchy",
    "w210_f32_gfx_08.ruchy",
    "w210_f32_gfx_09.ruchy",
    "w210_f32_gfx_10.ruchy",
    "w210_f32_gfx_11.ruchy",
    "w210_f32_gfx_12.ruchy",
    "w210_f32_gfx_13.ruchy",
    "w210_f32_gfx_14.ruchy",
    "w210_f32_gfx_15.ruchy",
    "w210_f32_gfx_16.ruchy",
    "w210_f32_gfx_17.ruchy",
    "w210_f32_gfx_18.ruchy",
    "w210_f32_gfx_19.ruchy",
    "w210_f32_gfx_20.ruchy",
    "w210_f32_gfx_21.ruchy",
    "w210_f32_gfx_22.ruchy",
    "w210_f32_gfx_23.ruchy",
    "w210_f32_gfx_24.ruchy",
    "w210_f32_gfx_25.ruchy",
    "w210_f32_gfx_26.ruchy",
    "w210_f32_gfx_27.ruchy",
    "w210_f32_gfx_28.ruchy",
    "w210_f32_gfx_29.ruchy",
    "w210_f32_gfx_30.ruchy",
    "w210_f32_gfx_31.ruchy",
    "w210_f32_gfx_32.ruchy",
    "w210_f32_gfx_33.ruchy",
    "w210_f32_gfx_34.ruchy",
    "w210_f32_gfx_35.ruchy",
    "w210_f32_gfx_36.ruchy",
    "w210_f32_gfx_37.ruchy",
    "w210_f32_gfx_38.ruchy",
    "w210_f32_gfx_39.ruchy",
    "w210_f32_gfx_40.ruchy",
    "w210_f32_gfx_41.ruchy",
    "w210_f32_gfx_42.ruchy",
    "w210_f32_gfx_43.ruchy",
    "w210_f32_gfx_44.ruchy",
    "w210_f32_gfx_45.ruchy",
    "w210_f32_gfx_46.ruchy",
    "w210_f32_gfx_47.ruchy",
    "w210_f32_gfx_48.ruchy",
    "w210_f32_gfx_49.ruchy",
    "w210_f32_gfx_50.ruchy",
    "w210_f32_gfx_51.ruchy",
    "w210_f32_gfx_52.ruchy",
    "w210_f32_gfx_53.ruchy",
    "w210_f32_gfx_54.ruchy",
    "w210_f32_gfx_55.ruchy",
    "w210_f32_gfx_56.ruchy",
    "w210_f32_gfx_57.ruchy",
    "w210_f32_gfx_58.ruchy",
    "w210_f32_gfx_59.ruchy",
    "w210_f32_gfx_60.ruchy",
    "w210_f32_gfx_61.ruchy",
    "w210_f32_gfx_62.ruchy",
    "w210_f32_gfx_63.ruchy",
    "w210_f32_gfx_64.ruchy",
    "w210_f32_gfx_65.ruchy",
    "w210_f32_gfx_66.ruchy",
    "w210_f32_gfx_67.ruchy",
    "w210_f32_gfx_68.ruchy",
    "w210_f32_gfx_69.ruchy",
    "w210_f32_gfx_70.ruchy",
    "w210_f32_gfx_71.ruchy",
    "w210_f32_gfx_72.ruchy",
    "w210_f32_gfx_73.ruchy",
    "w210_f32_gfx_74.ruchy",
];

const YAMLS: [&str; 25] = [
    "game_w210_ease_01.yaml",
    "game_w210_ease_02.yaml",
    "game_w210_ease_03.yaml",
    "game_w210_ease_04.yaml",
    "game_w210_ease_05.yaml",
    "game_w210_ease_06.yaml",
    "game_w210_ease_07.yaml",
    "game_w210_ease_08.yaml",
    "game_w210_ease_09.yaml",
    "game_w210_ease_10.yaml",
    "game_w210_ease_11.yaml",
    "game_w210_ease_12.yaml",
    "ml_w210_norm_01.yaml",
    "ml_w210_norm_02.yaml",
    "ml_w210_norm_03.yaml",
    "ml_w210_norm_04.yaml",
    "ml_w210_norm_05.yaml",
    "ml_w210_norm_06.yaml",
    "ml_w210_norm_07.yaml",
    "ml_w210_norm_08.yaml",
    "ml_w210_norm_09.yaml",
    "ml_w210_norm_10.yaml",
    "ml_w210_norm_11.yaml",
    "ml_w210_norm_12.yaml",
    "ml_w210_norm_13.yaml",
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
fn wave210_25_yaml_modules_batch_baked_and_verified() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w210-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");
    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 25 bundles")
    );
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify");
    assert!(
        bv.status.success() && String::from_utf8_lossy(&bv.stdout).contains("verified 25 bundles")
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave210_150_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w210-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    for name in SIMS_F64 {
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(name)).expect("read");
        let module = ruchy::lower::lower(
            &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
        );
        let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .expect("jit")
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write");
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
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(name)).expect("read");
        let module = ruchy::lower::lower(
            &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
        );
        let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .expect("jit")
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
        if let Some(ref wt_bin) = wt {
            let wf = dir.join(format!("{name}.wasm"));
            std::fs::write(&wf, &wasm).expect("write");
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
    let _ = std::fs::remove_dir_all(&dir);
}
