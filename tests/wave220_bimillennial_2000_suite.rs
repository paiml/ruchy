//! BIMILLENNIAL 2,000-FLAGSHIP-SIM & 250-PURE-YAML MILESTONE SUITE (v5.220.0):
//! - 250 new `< 4 KiB` zero-WASI flagship sims (`1751..=2000`, culminating in `bimillennial_2000_sovereign_apex.ruchy`).
//! - 25 new pure-YAML provable flagship games & ML kernels (reaching **250** YAML flagship modules!)
//!   verified via `ruchy bake --dir` + `ruchy bake --verify-dir`.

use std::path::Path;
use std::process::Command;

const SIMS_F64: [&str; 126] = [
    "bimill_f64_sim_001.ruchy",
    "bimill_f64_sim_002.ruchy",
    "bimill_f64_sim_003.ruchy",
    "bimill_f64_sim_004.ruchy",
    "bimill_f64_sim_005.ruchy",
    "bimill_f64_sim_006.ruchy",
    "bimill_f64_sim_007.ruchy",
    "bimill_f64_sim_008.ruchy",
    "bimill_f64_sim_009.ruchy",
    "bimill_f64_sim_010.ruchy",
    "bimill_f64_sim_011.ruchy",
    "bimill_f64_sim_012.ruchy",
    "bimill_f64_sim_013.ruchy",
    "bimill_f64_sim_014.ruchy",
    "bimill_f64_sim_015.ruchy",
    "bimill_f64_sim_016.ruchy",
    "bimill_f64_sim_017.ruchy",
    "bimill_f64_sim_018.ruchy",
    "bimill_f64_sim_019.ruchy",
    "bimill_f64_sim_020.ruchy",
    "bimill_f64_sim_021.ruchy",
    "bimill_f64_sim_022.ruchy",
    "bimill_f64_sim_023.ruchy",
    "bimill_f64_sim_024.ruchy",
    "bimill_f64_sim_025.ruchy",
    "bimill_f64_sim_026.ruchy",
    "bimill_f64_sim_027.ruchy",
    "bimill_f64_sim_028.ruchy",
    "bimill_f64_sim_029.ruchy",
    "bimill_f64_sim_030.ruchy",
    "bimill_f64_sim_031.ruchy",
    "bimill_f64_sim_032.ruchy",
    "bimill_f64_sim_033.ruchy",
    "bimill_f64_sim_034.ruchy",
    "bimill_f64_sim_035.ruchy",
    "bimill_f64_sim_036.ruchy",
    "bimill_f64_sim_037.ruchy",
    "bimill_f64_sim_038.ruchy",
    "bimill_f64_sim_039.ruchy",
    "bimill_f64_sim_040.ruchy",
    "bimill_f64_sim_041.ruchy",
    "bimill_f64_sim_042.ruchy",
    "bimill_f64_sim_043.ruchy",
    "bimill_f64_sim_044.ruchy",
    "bimill_f64_sim_045.ruchy",
    "bimill_f64_sim_046.ruchy",
    "bimill_f64_sim_047.ruchy",
    "bimill_f64_sim_048.ruchy",
    "bimill_f64_sim_049.ruchy",
    "bimill_f64_sim_050.ruchy",
    "bimill_f64_sim_051.ruchy",
    "bimill_f64_sim_052.ruchy",
    "bimill_f64_sim_053.ruchy",
    "bimill_f64_sim_054.ruchy",
    "bimill_f64_sim_055.ruchy",
    "bimill_f64_sim_056.ruchy",
    "bimill_f64_sim_057.ruchy",
    "bimill_f64_sim_058.ruchy",
    "bimill_f64_sim_059.ruchy",
    "bimill_f64_sim_060.ruchy",
    "bimill_f64_sim_061.ruchy",
    "bimill_f64_sim_062.ruchy",
    "bimill_f64_sim_063.ruchy",
    "bimill_f64_sim_064.ruchy",
    "bimill_f64_sim_065.ruchy",
    "bimill_f64_sim_066.ruchy",
    "bimill_f64_sim_067.ruchy",
    "bimill_f64_sim_068.ruchy",
    "bimill_f64_sim_069.ruchy",
    "bimill_f64_sim_070.ruchy",
    "bimill_f64_sim_071.ruchy",
    "bimill_f64_sim_072.ruchy",
    "bimill_f64_sim_073.ruchy",
    "bimill_f64_sim_074.ruchy",
    "bimill_f64_sim_075.ruchy",
    "bimill_f64_sim_076.ruchy",
    "bimill_f64_sim_077.ruchy",
    "bimill_f64_sim_078.ruchy",
    "bimill_f64_sim_079.ruchy",
    "bimill_f64_sim_080.ruchy",
    "bimill_f64_sim_081.ruchy",
    "bimill_f64_sim_082.ruchy",
    "bimill_f64_sim_083.ruchy",
    "bimill_f64_sim_084.ruchy",
    "bimill_f64_sim_085.ruchy",
    "bimill_f64_sim_086.ruchy",
    "bimill_f64_sim_087.ruchy",
    "bimill_f64_sim_088.ruchy",
    "bimill_f64_sim_089.ruchy",
    "bimill_f64_sim_090.ruchy",
    "bimill_f64_sim_091.ruchy",
    "bimill_f64_sim_092.ruchy",
    "bimill_f64_sim_093.ruchy",
    "bimill_f64_sim_094.ruchy",
    "bimill_f64_sim_095.ruchy",
    "bimill_f64_sim_096.ruchy",
    "bimill_f64_sim_097.ruchy",
    "bimill_f64_sim_098.ruchy",
    "bimill_f64_sim_099.ruchy",
    "bimill_f64_sim_100.ruchy",
    "bimill_f64_sim_101.ruchy",
    "bimill_f64_sim_102.ruchy",
    "bimill_f64_sim_103.ruchy",
    "bimill_f64_sim_104.ruchy",
    "bimill_f64_sim_105.ruchy",
    "bimill_f64_sim_106.ruchy",
    "bimill_f64_sim_107.ruchy",
    "bimill_f64_sim_108.ruchy",
    "bimill_f64_sim_109.ruchy",
    "bimill_f64_sim_110.ruchy",
    "bimill_f64_sim_111.ruchy",
    "bimill_f64_sim_112.ruchy",
    "bimill_f64_sim_113.ruchy",
    "bimill_f64_sim_114.ruchy",
    "bimill_f64_sim_115.ruchy",
    "bimill_f64_sim_116.ruchy",
    "bimill_f64_sim_117.ruchy",
    "bimill_f64_sim_118.ruchy",
    "bimill_f64_sim_119.ruchy",
    "bimill_f64_sim_120.ruchy",
    "bimill_f64_sim_121.ruchy",
    "bimill_f64_sim_122.ruchy",
    "bimill_f64_sim_123.ruchy",
    "bimill_f64_sim_124.ruchy",
    "bimill_f64_sim_125.ruchy",
    "bimillennial_2000_sovereign_apex.ruchy",
];

const SIMS_F32: [&str; 124] = [
    "bimill_f32_sim_001.ruchy",
    "bimill_f32_sim_002.ruchy",
    "bimill_f32_sim_003.ruchy",
    "bimill_f32_sim_004.ruchy",
    "bimill_f32_sim_005.ruchy",
    "bimill_f32_sim_006.ruchy",
    "bimill_f32_sim_007.ruchy",
    "bimill_f32_sim_008.ruchy",
    "bimill_f32_sim_009.ruchy",
    "bimill_f32_sim_010.ruchy",
    "bimill_f32_sim_011.ruchy",
    "bimill_f32_sim_012.ruchy",
    "bimill_f32_sim_013.ruchy",
    "bimill_f32_sim_014.ruchy",
    "bimill_f32_sim_015.ruchy",
    "bimill_f32_sim_016.ruchy",
    "bimill_f32_sim_017.ruchy",
    "bimill_f32_sim_018.ruchy",
    "bimill_f32_sim_019.ruchy",
    "bimill_f32_sim_020.ruchy",
    "bimill_f32_sim_021.ruchy",
    "bimill_f32_sim_022.ruchy",
    "bimill_f32_sim_023.ruchy",
    "bimill_f32_sim_024.ruchy",
    "bimill_f32_sim_025.ruchy",
    "bimill_f32_sim_026.ruchy",
    "bimill_f32_sim_027.ruchy",
    "bimill_f32_sim_028.ruchy",
    "bimill_f32_sim_029.ruchy",
    "bimill_f32_sim_030.ruchy",
    "bimill_f32_sim_031.ruchy",
    "bimill_f32_sim_032.ruchy",
    "bimill_f32_sim_033.ruchy",
    "bimill_f32_sim_034.ruchy",
    "bimill_f32_sim_035.ruchy",
    "bimill_f32_sim_036.ruchy",
    "bimill_f32_sim_037.ruchy",
    "bimill_f32_sim_038.ruchy",
    "bimill_f32_sim_039.ruchy",
    "bimill_f32_sim_040.ruchy",
    "bimill_f32_sim_041.ruchy",
    "bimill_f32_sim_042.ruchy",
    "bimill_f32_sim_043.ruchy",
    "bimill_f32_sim_044.ruchy",
    "bimill_f32_sim_045.ruchy",
    "bimill_f32_sim_046.ruchy",
    "bimill_f32_sim_047.ruchy",
    "bimill_f32_sim_048.ruchy",
    "bimill_f32_sim_049.ruchy",
    "bimill_f32_sim_050.ruchy",
    "bimill_f32_sim_051.ruchy",
    "bimill_f32_sim_052.ruchy",
    "bimill_f32_sim_053.ruchy",
    "bimill_f32_sim_054.ruchy",
    "bimill_f32_sim_055.ruchy",
    "bimill_f32_sim_056.ruchy",
    "bimill_f32_sim_057.ruchy",
    "bimill_f32_sim_058.ruchy",
    "bimill_f32_sim_059.ruchy",
    "bimill_f32_sim_060.ruchy",
    "bimill_f32_sim_061.ruchy",
    "bimill_f32_sim_062.ruchy",
    "bimill_f32_sim_063.ruchy",
    "bimill_f32_sim_064.ruchy",
    "bimill_f32_sim_065.ruchy",
    "bimill_f32_sim_066.ruchy",
    "bimill_f32_sim_067.ruchy",
    "bimill_f32_sim_068.ruchy",
    "bimill_f32_sim_069.ruchy",
    "bimill_f32_sim_070.ruchy",
    "bimill_f32_sim_071.ruchy",
    "bimill_f32_sim_072.ruchy",
    "bimill_f32_sim_073.ruchy",
    "bimill_f32_sim_074.ruchy",
    "bimill_f32_sim_075.ruchy",
    "bimill_f32_sim_076.ruchy",
    "bimill_f32_sim_077.ruchy",
    "bimill_f32_sim_078.ruchy",
    "bimill_f32_sim_079.ruchy",
    "bimill_f32_sim_080.ruchy",
    "bimill_f32_sim_081.ruchy",
    "bimill_f32_sim_082.ruchy",
    "bimill_f32_sim_083.ruchy",
    "bimill_f32_sim_084.ruchy",
    "bimill_f32_sim_085.ruchy",
    "bimill_f32_sim_086.ruchy",
    "bimill_f32_sim_087.ruchy",
    "bimill_f32_sim_088.ruchy",
    "bimill_f32_sim_089.ruchy",
    "bimill_f32_sim_090.ruchy",
    "bimill_f32_sim_091.ruchy",
    "bimill_f32_sim_092.ruchy",
    "bimill_f32_sim_093.ruchy",
    "bimill_f32_sim_094.ruchy",
    "bimill_f32_sim_095.ruchy",
    "bimill_f32_sim_096.ruchy",
    "bimill_f32_sim_097.ruchy",
    "bimill_f32_sim_098.ruchy",
    "bimill_f32_sim_099.ruchy",
    "bimill_f32_sim_100.ruchy",
    "bimill_f32_sim_101.ruchy",
    "bimill_f32_sim_102.ruchy",
    "bimill_f32_sim_103.ruchy",
    "bimill_f32_sim_104.ruchy",
    "bimill_f32_sim_105.ruchy",
    "bimill_f32_sim_106.ruchy",
    "bimill_f32_sim_107.ruchy",
    "bimill_f32_sim_108.ruchy",
    "bimill_f32_sim_109.ruchy",
    "bimill_f32_sim_110.ruchy",
    "bimill_f32_sim_111.ruchy",
    "bimill_f32_sim_112.ruchy",
    "bimill_f32_sim_113.ruchy",
    "bimill_f32_sim_114.ruchy",
    "bimill_f32_sim_115.ruchy",
    "bimill_f32_sim_116.ruchy",
    "bimill_f32_sim_117.ruchy",
    "bimill_f32_sim_118.ruchy",
    "bimill_f32_sim_119.ruchy",
    "bimill_f32_sim_120.ruchy",
    "bimill_f32_sim_121.ruchy",
    "bimill_f32_sim_122.ruchy",
    "bimill_f32_sim_123.ruchy",
    "bimill_f32_sim_124.ruchy",
];

const YAMLS: [&str; 25] = [
    "game_bimill_sim_01.yaml",
    "game_bimill_sim_02.yaml",
    "game_bimill_sim_03.yaml",
    "game_bimill_sim_04.yaml",
    "game_bimill_sim_05.yaml",
    "game_bimill_sim_06.yaml",
    "game_bimill_sim_07.yaml",
    "game_bimill_sim_08.yaml",
    "game_bimill_sim_09.yaml",
    "game_bimill_sim_10.yaml",
    "game_bimill_sim_11.yaml",
    "game_bimill_sim_12.yaml",
    "ml_bimill_kernel_01.yaml",
    "ml_bimill_kernel_02.yaml",
    "ml_bimill_kernel_03.yaml",
    "ml_bimill_kernel_04.yaml",
    "ml_bimill_kernel_05.yaml",
    "ml_bimill_kernel_06.yaml",
    "ml_bimill_kernel_07.yaml",
    "ml_bimill_kernel_08.yaml",
    "ml_bimill_kernel_09.yaml",
    "ml_bimill_kernel_10.yaml",
    "ml_bimill_kernel_11.yaml",
    "ml_bimill_kernel_12.yaml",
    "quarter_millennium_250_yaml_apex.yaml",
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
fn wave220_quarter_millennium_250_yaml_modules_batch_baked_and_verified() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w220-yaml-{}", std::process::id()));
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
fn wave220_bimillennial_250_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w220-sims-{}", std::process::id()));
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
