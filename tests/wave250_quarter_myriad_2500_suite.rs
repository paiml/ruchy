//! QUARTER-MYRIAD 2,500 SIMS + TERCENTENNIAL 300 YAML + 120 BUILT-INS SUITE (v5.250.0).

use std::path::Path;
use std::process::Command;

const SIMS_F64: [&str; 300] = [
    "qm_gelu_silu_001.ruchy",
    "qm_gelu_silu_002.ruchy",
    "qm_gelu_silu_003.ruchy",
    "qm_gelu_silu_004.ruchy",
    "qm_gelu_silu_005.ruchy",
    "qm_gelu_silu_006.ruchy",
    "qm_gelu_silu_007.ruchy",
    "qm_gelu_silu_008.ruchy",
    "qm_gelu_silu_009.ruchy",
    "qm_gelu_silu_010.ruchy",
    "qm_gelu_silu_011.ruchy",
    "qm_gelu_silu_012.ruchy",
    "qm_gelu_silu_013.ruchy",
    "qm_gelu_silu_014.ruchy",
    "qm_gelu_silu_015.ruchy",
    "qm_gelu_silu_016.ruchy",
    "qm_gelu_silu_017.ruchy",
    "qm_gelu_silu_018.ruchy",
    "qm_gelu_silu_019.ruchy",
    "qm_gelu_silu_020.ruchy",
    "qm_gelu_silu_021.ruchy",
    "qm_gelu_silu_022.ruchy",
    "qm_gelu_silu_023.ruchy",
    "qm_gelu_silu_024.ruchy",
    "qm_gelu_silu_025.ruchy",
    "qm_gelu_silu_026.ruchy",
    "qm_gelu_silu_027.ruchy",
    "qm_gelu_silu_028.ruchy",
    "qm_gelu_silu_029.ruchy",
    "qm_gelu_silu_030.ruchy",
    "qm_gelu_silu_031.ruchy",
    "qm_gelu_silu_032.ruchy",
    "qm_gelu_silu_033.ruchy",
    "qm_gelu_silu_034.ruchy",
    "qm_gelu_silu_035.ruchy",
    "qm_gelu_silu_036.ruchy",
    "qm_gelu_silu_037.ruchy",
    "qm_gelu_silu_038.ruchy",
    "qm_gelu_silu_039.ruchy",
    "qm_gelu_silu_040.ruchy",
    "qm_gelu_silu_041.ruchy",
    "qm_gelu_silu_042.ruchy",
    "qm_gelu_silu_043.ruchy",
    "qm_gelu_silu_044.ruchy",
    "qm_gelu_silu_045.ruchy",
    "qm_gelu_silu_046.ruchy",
    "qm_gelu_silu_047.ruchy",
    "qm_gelu_silu_048.ruchy",
    "qm_gelu_silu_049.ruchy",
    "qm_gelu_silu_050.ruchy",
    "qm_gelu_silu_051.ruchy",
    "qm_gelu_silu_052.ruchy",
    "qm_gelu_silu_053.ruchy",
    "qm_gelu_silu_054.ruchy",
    "qm_gelu_silu_055.ruchy",
    "qm_gelu_silu_056.ruchy",
    "qm_gelu_silu_057.ruchy",
    "qm_gelu_silu_058.ruchy",
    "qm_gelu_silu_059.ruchy",
    "qm_gelu_silu_060.ruchy",
    "qm_gelu_silu_061.ruchy",
    "qm_gelu_silu_062.ruchy",
    "qm_gelu_silu_063.ruchy",
    "qm_gelu_silu_064.ruchy",
    "qm_gelu_silu_065.ruchy",
    "qm_gelu_silu_066.ruchy",
    "qm_gelu_silu_067.ruchy",
    "qm_gelu_silu_068.ruchy",
    "qm_gelu_silu_069.ruchy",
    "qm_gelu_silu_070.ruchy",
    "qm_gelu_silu_071.ruchy",
    "qm_gelu_silu_072.ruchy",
    "qm_gelu_silu_073.ruchy",
    "qm_gelu_silu_074.ruchy",
    "qm_gelu_silu_075.ruchy",
    "qm_gelu_silu_076.ruchy",
    "qm_gelu_silu_077.ruchy",
    "qm_gelu_silu_078.ruchy",
    "qm_gelu_silu_079.ruchy",
    "qm_gelu_silu_080.ruchy",
    "qm_gelu_silu_081.ruchy",
    "qm_gelu_silu_082.ruchy",
    "qm_gelu_silu_083.ruchy",
    "qm_gelu_silu_084.ruchy",
    "qm_gelu_silu_085.ruchy",
    "qm_gelu_silu_086.ruchy",
    "qm_gelu_silu_087.ruchy",
    "qm_gelu_silu_088.ruchy",
    "qm_gelu_silu_089.ruchy",
    "qm_gelu_silu_090.ruchy",
    "qm_gelu_silu_091.ruchy",
    "qm_gelu_silu_092.ruchy",
    "qm_gelu_silu_093.ruchy",
    "qm_gelu_silu_094.ruchy",
    "qm_gelu_silu_095.ruchy",
    "qm_gelu_silu_096.ruchy",
    "qm_gelu_silu_097.ruchy",
    "qm_gelu_silu_098.ruchy",
    "qm_gelu_silu_099.ruchy",
    "qm_sign_relu64_001.ruchy",
    "qm_sign_relu64_002.ruchy",
    "qm_sign_relu64_003.ruchy",
    "qm_sign_relu64_004.ruchy",
    "qm_sign_relu64_005.ruchy",
    "qm_sign_relu64_006.ruchy",
    "qm_sign_relu64_007.ruchy",
    "qm_sign_relu64_008.ruchy",
    "qm_sign_relu64_009.ruchy",
    "qm_sign_relu64_010.ruchy",
    "qm_sign_relu64_011.ruchy",
    "qm_sign_relu64_012.ruchy",
    "qm_sign_relu64_013.ruchy",
    "qm_sign_relu64_014.ruchy",
    "qm_sign_relu64_015.ruchy",
    "qm_sign_relu64_016.ruchy",
    "qm_sign_relu64_017.ruchy",
    "qm_sign_relu64_018.ruchy",
    "qm_sign_relu64_019.ruchy",
    "qm_sign_relu64_020.ruchy",
    "qm_sign_relu64_021.ruchy",
    "qm_sign_relu64_022.ruchy",
    "qm_sign_relu64_023.ruchy",
    "qm_sign_relu64_024.ruchy",
    "qm_sign_relu64_025.ruchy",
    "qm_sign_relu64_026.ruchy",
    "qm_sign_relu64_027.ruchy",
    "qm_sign_relu64_028.ruchy",
    "qm_sign_relu64_029.ruchy",
    "qm_sign_relu64_030.ruchy",
    "qm_sign_relu64_031.ruchy",
    "qm_sign_relu64_032.ruchy",
    "qm_sign_relu64_033.ruchy",
    "qm_sign_relu64_034.ruchy",
    "qm_sign_relu64_035.ruchy",
    "qm_sign_relu64_036.ruchy",
    "qm_sign_relu64_037.ruchy",
    "qm_sign_relu64_038.ruchy",
    "qm_sign_relu64_039.ruchy",
    "qm_sign_relu64_040.ruchy",
    "qm_sign_relu64_041.ruchy",
    "qm_sign_relu64_042.ruchy",
    "qm_sign_relu64_043.ruchy",
    "qm_sign_relu64_044.ruchy",
    "qm_sign_relu64_045.ruchy",
    "qm_sign_relu64_046.ruchy",
    "qm_sign_relu64_047.ruchy",
    "qm_sign_relu64_048.ruchy",
    "qm_sign_relu64_049.ruchy",
    "qm_sign_relu64_050.ruchy",
    "qm_sign_relu64_051.ruchy",
    "qm_sign_relu64_052.ruchy",
    "qm_sign_relu64_053.ruchy",
    "qm_sign_relu64_054.ruchy",
    "qm_sign_relu64_055.ruchy",
    "qm_sign_relu64_056.ruchy",
    "qm_sign_relu64_057.ruchy",
    "qm_sign_relu64_058.ruchy",
    "qm_sign_relu64_059.ruchy",
    "qm_sign_relu64_060.ruchy",
    "qm_sign_relu64_061.ruchy",
    "qm_sign_relu64_062.ruchy",
    "qm_sign_relu64_063.ruchy",
    "qm_sign_relu64_064.ruchy",
    "qm_sign_relu64_065.ruchy",
    "qm_sign_relu64_066.ruchy",
    "qm_sign_relu64_067.ruchy",
    "qm_sign_relu64_068.ruchy",
    "qm_sign_relu64_069.ruchy",
    "qm_sign_relu64_070.ruchy",
    "qm_sign_relu64_071.ruchy",
    "qm_sign_relu64_072.ruchy",
    "qm_sign_relu64_073.ruchy",
    "qm_sign_relu64_074.ruchy",
    "qm_sign_relu64_075.ruchy",
    "qm_sign_relu64_076.ruchy",
    "qm_sign_relu64_077.ruchy",
    "qm_sign_relu64_078.ruchy",
    "qm_sign_relu64_079.ruchy",
    "qm_sign_relu64_080.ruchy",
    "qm_sign_relu64_081.ruchy",
    "qm_sign_relu64_082.ruchy",
    "qm_sign_relu64_083.ruchy",
    "qm_sign_relu64_084.ruchy",
    "qm_sign_relu64_085.ruchy",
    "qm_sign_relu64_086.ruchy",
    "qm_sign_relu64_087.ruchy",
    "qm_sign_relu64_088.ruchy",
    "qm_sign_relu64_089.ruchy",
    "qm_sign_relu64_090.ruchy",
    "qm_sign_relu64_091.ruchy",
    "qm_sign_relu64_092.ruchy",
    "qm_sign_relu64_093.ruchy",
    "qm_sign_relu64_094.ruchy",
    "qm_sign_relu64_095.ruchy",
    "qm_sign_relu64_096.ruchy",
    "qm_sign_relu64_097.ruchy",
    "qm_sign_relu64_098.ruchy",
    "qm_sign_relu64_099.ruchy",
    "qm_sign_relu64_100.ruchy",
    "qm_silu_sim_001.ruchy",
    "qm_silu_sim_002.ruchy",
    "qm_silu_sim_003.ruchy",
    "qm_silu_sim_004.ruchy",
    "qm_silu_sim_005.ruchy",
    "qm_silu_sim_006.ruchy",
    "qm_silu_sim_007.ruchy",
    "qm_silu_sim_008.ruchy",
    "qm_silu_sim_009.ruchy",
    "qm_silu_sim_010.ruchy",
    "qm_silu_sim_011.ruchy",
    "qm_silu_sim_012.ruchy",
    "qm_silu_sim_013.ruchy",
    "qm_silu_sim_014.ruchy",
    "qm_silu_sim_015.ruchy",
    "qm_silu_sim_016.ruchy",
    "qm_silu_sim_017.ruchy",
    "qm_silu_sim_018.ruchy",
    "qm_silu_sim_019.ruchy",
    "qm_silu_sim_020.ruchy",
    "qm_silu_sim_021.ruchy",
    "qm_silu_sim_022.ruchy",
    "qm_silu_sim_023.ruchy",
    "qm_silu_sim_024.ruchy",
    "qm_silu_sim_025.ruchy",
    "qm_silu_sim_026.ruchy",
    "qm_silu_sim_027.ruchy",
    "qm_silu_sim_028.ruchy",
    "qm_silu_sim_029.ruchy",
    "qm_silu_sim_030.ruchy",
    "qm_silu_sim_031.ruchy",
    "qm_silu_sim_032.ruchy",
    "qm_silu_sim_033.ruchy",
    "qm_silu_sim_034.ruchy",
    "qm_silu_sim_035.ruchy",
    "qm_silu_sim_036.ruchy",
    "qm_silu_sim_037.ruchy",
    "qm_silu_sim_038.ruchy",
    "qm_silu_sim_039.ruchy",
    "qm_silu_sim_040.ruchy",
    "qm_silu_sim_041.ruchy",
    "qm_silu_sim_042.ruchy",
    "qm_silu_sim_043.ruchy",
    "qm_silu_sim_044.ruchy",
    "qm_silu_sim_045.ruchy",
    "qm_silu_sim_046.ruchy",
    "qm_silu_sim_047.ruchy",
    "qm_silu_sim_048.ruchy",
    "qm_silu_sim_049.ruchy",
    "qm_silu_sim_050.ruchy",
    "qm_silu_sim_051.ruchy",
    "qm_silu_sim_052.ruchy",
    "qm_silu_sim_053.ruchy",
    "qm_silu_sim_054.ruchy",
    "qm_silu_sim_055.ruchy",
    "qm_silu_sim_056.ruchy",
    "qm_silu_sim_057.ruchy",
    "qm_silu_sim_058.ruchy",
    "qm_silu_sim_059.ruchy",
    "qm_silu_sim_060.ruchy",
    "qm_silu_sim_061.ruchy",
    "qm_silu_sim_062.ruchy",
    "qm_silu_sim_063.ruchy",
    "qm_silu_sim_064.ruchy",
    "qm_silu_sim_065.ruchy",
    "qm_silu_sim_066.ruchy",
    "qm_silu_sim_067.ruchy",
    "qm_silu_sim_068.ruchy",
    "qm_silu_sim_069.ruchy",
    "qm_silu_sim_070.ruchy",
    "qm_silu_sim_071.ruchy",
    "qm_silu_sim_072.ruchy",
    "qm_silu_sim_073.ruchy",
    "qm_silu_sim_074.ruchy",
    "qm_silu_sim_075.ruchy",
    "qm_silu_sim_076.ruchy",
    "qm_silu_sim_077.ruchy",
    "qm_silu_sim_078.ruchy",
    "qm_silu_sim_079.ruchy",
    "qm_silu_sim_080.ruchy",
    "qm_silu_sim_081.ruchy",
    "qm_silu_sim_082.ruchy",
    "qm_silu_sim_083.ruchy",
    "qm_silu_sim_084.ruchy",
    "qm_silu_sim_085.ruchy",
    "qm_silu_sim_086.ruchy",
    "qm_silu_sim_087.ruchy",
    "qm_silu_sim_088.ruchy",
    "qm_silu_sim_089.ruchy",
    "qm_silu_sim_090.ruchy",
    "qm_silu_sim_091.ruchy",
    "qm_silu_sim_092.ruchy",
    "qm_silu_sim_093.ruchy",
    "qm_silu_sim_094.ruchy",
    "qm_silu_sim_095.ruchy",
    "qm_silu_sim_096.ruchy",
    "qm_silu_sim_097.ruchy",
    "qm_silu_sim_098.ruchy",
    "qm_silu_sim_099.ruchy",
    "qm_silu_sim_100.ruchy",
    "quarter_myriad_2500_sovereign.ruchy",
];

const SIMS_F32: [&str; 100] = [
    "qm_relu32_sim_001.ruchy",
    "qm_relu32_sim_002.ruchy",
    "qm_relu32_sim_003.ruchy",
    "qm_relu32_sim_004.ruchy",
    "qm_relu32_sim_005.ruchy",
    "qm_relu32_sim_006.ruchy",
    "qm_relu32_sim_007.ruchy",
    "qm_relu32_sim_008.ruchy",
    "qm_relu32_sim_009.ruchy",
    "qm_relu32_sim_010.ruchy",
    "qm_relu32_sim_011.ruchy",
    "qm_relu32_sim_012.ruchy",
    "qm_relu32_sim_013.ruchy",
    "qm_relu32_sim_014.ruchy",
    "qm_relu32_sim_015.ruchy",
    "qm_relu32_sim_016.ruchy",
    "qm_relu32_sim_017.ruchy",
    "qm_relu32_sim_018.ruchy",
    "qm_relu32_sim_019.ruchy",
    "qm_relu32_sim_020.ruchy",
    "qm_relu32_sim_021.ruchy",
    "qm_relu32_sim_022.ruchy",
    "qm_relu32_sim_023.ruchy",
    "qm_relu32_sim_024.ruchy",
    "qm_relu32_sim_025.ruchy",
    "qm_relu32_sim_026.ruchy",
    "qm_relu32_sim_027.ruchy",
    "qm_relu32_sim_028.ruchy",
    "qm_relu32_sim_029.ruchy",
    "qm_relu32_sim_030.ruchy",
    "qm_relu32_sim_031.ruchy",
    "qm_relu32_sim_032.ruchy",
    "qm_relu32_sim_033.ruchy",
    "qm_relu32_sim_034.ruchy",
    "qm_relu32_sim_035.ruchy",
    "qm_relu32_sim_036.ruchy",
    "qm_relu32_sim_037.ruchy",
    "qm_relu32_sim_038.ruchy",
    "qm_relu32_sim_039.ruchy",
    "qm_relu32_sim_040.ruchy",
    "qm_relu32_sim_041.ruchy",
    "qm_relu32_sim_042.ruchy",
    "qm_relu32_sim_043.ruchy",
    "qm_relu32_sim_044.ruchy",
    "qm_relu32_sim_045.ruchy",
    "qm_relu32_sim_046.ruchy",
    "qm_relu32_sim_047.ruchy",
    "qm_relu32_sim_048.ruchy",
    "qm_relu32_sim_049.ruchy",
    "qm_relu32_sim_050.ruchy",
    "qm_relu32_sim_051.ruchy",
    "qm_relu32_sim_052.ruchy",
    "qm_relu32_sim_053.ruchy",
    "qm_relu32_sim_054.ruchy",
    "qm_relu32_sim_055.ruchy",
    "qm_relu32_sim_056.ruchy",
    "qm_relu32_sim_057.ruchy",
    "qm_relu32_sim_058.ruchy",
    "qm_relu32_sim_059.ruchy",
    "qm_relu32_sim_060.ruchy",
    "qm_relu32_sim_061.ruchy",
    "qm_relu32_sim_062.ruchy",
    "qm_relu32_sim_063.ruchy",
    "qm_relu32_sim_064.ruchy",
    "qm_relu32_sim_065.ruchy",
    "qm_relu32_sim_066.ruchy",
    "qm_relu32_sim_067.ruchy",
    "qm_relu32_sim_068.ruchy",
    "qm_relu32_sim_069.ruchy",
    "qm_relu32_sim_070.ruchy",
    "qm_relu32_sim_071.ruchy",
    "qm_relu32_sim_072.ruchy",
    "qm_relu32_sim_073.ruchy",
    "qm_relu32_sim_074.ruchy",
    "qm_relu32_sim_075.ruchy",
    "qm_relu32_sim_076.ruchy",
    "qm_relu32_sim_077.ruchy",
    "qm_relu32_sim_078.ruchy",
    "qm_relu32_sim_079.ruchy",
    "qm_relu32_sim_080.ruchy",
    "qm_relu32_sim_081.ruchy",
    "qm_relu32_sim_082.ruchy",
    "qm_relu32_sim_083.ruchy",
    "qm_relu32_sim_084.ruchy",
    "qm_relu32_sim_085.ruchy",
    "qm_relu32_sim_086.ruchy",
    "qm_relu32_sim_087.ruchy",
    "qm_relu32_sim_088.ruchy",
    "qm_relu32_sim_089.ruchy",
    "qm_relu32_sim_090.ruchy",
    "qm_relu32_sim_091.ruchy",
    "qm_relu32_sim_092.ruchy",
    "qm_relu32_sim_093.ruchy",
    "qm_relu32_sim_094.ruchy",
    "qm_relu32_sim_095.ruchy",
    "qm_relu32_sim_096.ruchy",
    "qm_relu32_sim_097.ruchy",
    "qm_relu32_sim_098.ruchy",
    "qm_relu32_sim_099.ruchy",
    "qm_relu32_sim_100.ruchy",
];

const YAMLS: [&str; 25] = [
    "game_tercent_dir_01.yaml",
    "game_tercent_dir_02.yaml",
    "game_tercent_dir_03.yaml",
    "game_tercent_dir_04.yaml",
    "game_tercent_dir_05.yaml",
    "game_tercent_dir_06.yaml",
    "game_tercent_dir_07.yaml",
    "game_tercent_dir_08.yaml",
    "game_tercent_dir_09.yaml",
    "game_tercent_dir_10.yaml",
    "game_tercent_dir_11.yaml",
    "game_tercent_dir_12.yaml",
    "ml_tercent_ffn_01.yaml",
    "ml_tercent_ffn_02.yaml",
    "ml_tercent_ffn_03.yaml",
    "ml_tercent_ffn_04.yaml",
    "ml_tercent_ffn_05.yaml",
    "ml_tercent_ffn_06.yaml",
    "ml_tercent_ffn_07.yaml",
    "ml_tercent_ffn_08.yaml",
    "ml_tercent_ffn_09.yaml",
    "ml_tercent_ffn_10.yaml",
    "ml_tercent_ffn_11.yaml",
    "ml_tercent_ffn_12.yaml",
    "tercentennial_300_yaml_apex.yaml",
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
fn wave250_tercentennial_300_yaml_modules_batch_baked_and_verified() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w250-yaml-{}", std::process::id()));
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
fn wave250_quarter_myriad_400_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w250-sims-{}", std::process::id()));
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
