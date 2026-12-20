//! BICENTENNIAL 200 PURE-YAML MODULES + 1,600 FLAGSHIP SIMS + `ruchy policy --inspect` (v5.200.0).

use std::path::Path;
use std::process::Command;

const SIMS_F64: [&str; 51] = [
    "bicent_f64_sim_01.ruchy",
    "bicent_f64_sim_02.ruchy",
    "bicent_f64_sim_03.ruchy",
    "bicent_f64_sim_04.ruchy",
    "bicent_f64_sim_05.ruchy",
    "bicent_f64_sim_06.ruchy",
    "bicent_f64_sim_07.ruchy",
    "bicent_f64_sim_08.ruchy",
    "bicent_f64_sim_09.ruchy",
    "bicent_f64_sim_10.ruchy",
    "bicent_f64_sim_11.ruchy",
    "bicent_f64_sim_12.ruchy",
    "bicent_f64_sim_13.ruchy",
    "bicent_f64_sim_14.ruchy",
    "bicent_f64_sim_15.ruchy",
    "bicent_f64_sim_16.ruchy",
    "bicent_f64_sim_17.ruchy",
    "bicent_f64_sim_18.ruchy",
    "bicent_f64_sim_19.ruchy",
    "bicent_f64_sim_20.ruchy",
    "bicent_f64_sim_21.ruchy",
    "bicent_f64_sim_22.ruchy",
    "bicent_f64_sim_23.ruchy",
    "bicent_f64_sim_24.ruchy",
    "bicent_f64_sim_25.ruchy",
    "bicent_f64_sim_26.ruchy",
    "bicent_f64_sim_27.ruchy",
    "bicent_f64_sim_28.ruchy",
    "bicent_f64_sim_29.ruchy",
    "bicent_f64_sim_30.ruchy",
    "bicent_f64_sim_31.ruchy",
    "bicent_f64_sim_32.ruchy",
    "bicent_f64_sim_33.ruchy",
    "bicent_f64_sim_34.ruchy",
    "bicent_f64_sim_35.ruchy",
    "bicent_f64_sim_36.ruchy",
    "bicent_f64_sim_37.ruchy",
    "bicent_f64_sim_38.ruchy",
    "bicent_f64_sim_39.ruchy",
    "bicent_f64_sim_40.ruchy",
    "bicent_f64_sim_41.ruchy",
    "bicent_f64_sim_42.ruchy",
    "bicent_f64_sim_43.ruchy",
    "bicent_f64_sim_44.ruchy",
    "bicent_f64_sim_45.ruchy",
    "bicent_f64_sim_46.ruchy",
    "bicent_f64_sim_47.ruchy",
    "bicent_f64_sim_48.ruchy",
    "bicent_f64_sim_49.ruchy",
    "bicent_f64_sim_50.ruchy",
    "bicentennial_200_yaml_1600_sims.ruchy",
];

const SIMS_F32: [&str; 49] = [
    "bicent_f32_sim_01.ruchy",
    "bicent_f32_sim_02.ruchy",
    "bicent_f32_sim_03.ruchy",
    "bicent_f32_sim_04.ruchy",
    "bicent_f32_sim_05.ruchy",
    "bicent_f32_sim_06.ruchy",
    "bicent_f32_sim_07.ruchy",
    "bicent_f32_sim_08.ruchy",
    "bicent_f32_sim_09.ruchy",
    "bicent_f32_sim_10.ruchy",
    "bicent_f32_sim_11.ruchy",
    "bicent_f32_sim_12.ruchy",
    "bicent_f32_sim_13.ruchy",
    "bicent_f32_sim_14.ruchy",
    "bicent_f32_sim_15.ruchy",
    "bicent_f32_sim_16.ruchy",
    "bicent_f32_sim_17.ruchy",
    "bicent_f32_sim_18.ruchy",
    "bicent_f32_sim_19.ruchy",
    "bicent_f32_sim_20.ruchy",
    "bicent_f32_sim_21.ruchy",
    "bicent_f32_sim_22.ruchy",
    "bicent_f32_sim_23.ruchy",
    "bicent_f32_sim_24.ruchy",
    "bicent_f32_sim_25.ruchy",
    "bicent_f32_sim_26.ruchy",
    "bicent_f32_sim_27.ruchy",
    "bicent_f32_sim_28.ruchy",
    "bicent_f32_sim_29.ruchy",
    "bicent_f32_sim_30.ruchy",
    "bicent_f32_sim_31.ruchy",
    "bicent_f32_sim_32.ruchy",
    "bicent_f32_sim_33.ruchy",
    "bicent_f32_sim_34.ruchy",
    "bicent_f32_sim_35.ruchy",
    "bicent_f32_sim_36.ruchy",
    "bicent_f32_sim_37.ruchy",
    "bicent_f32_sim_38.ruchy",
    "bicent_f32_sim_39.ruchy",
    "bicent_f32_sim_40.ruchy",
    "bicent_f32_sim_41.ruchy",
    "bicent_f32_sim_42.ruchy",
    "bicent_f32_sim_43.ruchy",
    "bicent_f32_sim_44.ruchy",
    "bicent_f32_sim_45.ruchy",
    "bicent_f32_sim_46.ruchy",
    "bicent_f32_sim_47.ruchy",
    "bicent_f32_sim_48.ruchy",
    "bicent_f32_sim_49.ruchy",
];

const YAMLS: [&str; 50] = [
    "bicentennial_200_yaml_apex.yaml",
    "game_bicent_sim_01.yaml",
    "game_bicent_sim_02.yaml",
    "game_bicent_sim_03.yaml",
    "game_bicent_sim_04.yaml",
    "game_bicent_sim_05.yaml",
    "game_bicent_sim_06.yaml",
    "game_bicent_sim_07.yaml",
    "game_bicent_sim_08.yaml",
    "game_bicent_sim_09.yaml",
    "game_bicent_sim_10.yaml",
    "game_bicent_sim_11.yaml",
    "game_bicent_sim_12.yaml",
    "game_bicent_sim_13.yaml",
    "game_bicent_sim_14.yaml",
    "game_bicent_sim_15.yaml",
    "game_bicent_sim_16.yaml",
    "game_bicent_sim_17.yaml",
    "game_bicent_sim_18.yaml",
    "game_bicent_sim_19.yaml",
    "game_bicent_sim_20.yaml",
    "game_bicent_sim_21.yaml",
    "game_bicent_sim_22.yaml",
    "game_bicent_sim_23.yaml",
    "game_bicent_sim_24.yaml",
    "ml_bicent_kernel_01.yaml",
    "ml_bicent_kernel_02.yaml",
    "ml_bicent_kernel_03.yaml",
    "ml_bicent_kernel_04.yaml",
    "ml_bicent_kernel_05.yaml",
    "ml_bicent_kernel_06.yaml",
    "ml_bicent_kernel_07.yaml",
    "ml_bicent_kernel_08.yaml",
    "ml_bicent_kernel_09.yaml",
    "ml_bicent_kernel_10.yaml",
    "ml_bicent_kernel_11.yaml",
    "ml_bicent_kernel_12.yaml",
    "ml_bicent_kernel_13.yaml",
    "ml_bicent_kernel_14.yaml",
    "ml_bicent_kernel_15.yaml",
    "ml_bicent_kernel_16.yaml",
    "ml_bicent_kernel_17.yaml",
    "ml_bicent_kernel_18.yaml",
    "ml_bicent_kernel_19.yaml",
    "ml_bicent_kernel_20.yaml",
    "ml_bicent_kernel_21.yaml",
    "ml_bicent_kernel_22.yaml",
    "ml_bicent_kernel_23.yaml",
    "ml_bicent_kernel_24.yaml",
    "ml_bicent_kernel_25.yaml",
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
fn wave200_policy_inspect_and_50_bicentennial_yaml_modules() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w200-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let apr = root.join("bicent.apr");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");

    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }

    // Batch bake + verify all 50 new pure-YAML modules (reaching 200 pure-YAML total!)
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 50 bundles"),
        "bake --dir failed"
    );
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify-dir");
    assert!(
        bv.status.success() && String::from_utf8_lossy(&bv.stdout).contains("verified 50 bundles"),
        "verify-dir failed"
    );

    // Train policy & inspect JSON telemetry
    let tr = Command::new(bin)
        .args(["policy", "--train"])
        .arg(&apr)
        .arg("examples/yaml/bicentennial_200_yaml_apex.yaml")
        .output()
        .expect("train");
    assert!(tr.status.success(), "train failed");
    let ins = Command::new(bin)
        .args(["policy", "--inspect"])
        .arg(&apr)
        .output()
        .expect("inspect");
    let json = String::from_utf8_lossy(&ins.stdout);
    assert!(
        ins.status.success()
            && json.contains("\"schema\":\"aprender-rl-policy-v1\"")
            && json.contains("\"updates\":1"),
        "inspect failed: {json}{}",
        String::from_utf8_lossy(&ins.stderr)
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave200_100_bicentennial_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w200-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");

    for name in SIMS_F64 {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path).expect("read");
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
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path).expect("read");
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
