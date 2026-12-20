//! Wave 230 Suite (v5.230.0): `erf_f64`, `gelu_f64`, `cbrt_f64`, `exp2_f64` (116 built-ins), 275 YAML & 2,100 sims.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 100] = [
    "unvigintuple_2100_gaussian_apex.ruchy",
    "w230_cbrt_vol_01.ruchy",
    "w230_cbrt_vol_02.ruchy",
    "w230_cbrt_vol_03.ruchy",
    "w230_cbrt_vol_04.ruchy",
    "w230_cbrt_vol_05.ruchy",
    "w230_cbrt_vol_06.ruchy",
    "w230_cbrt_vol_07.ruchy",
    "w230_cbrt_vol_08.ruchy",
    "w230_cbrt_vol_09.ruchy",
    "w230_cbrt_vol_10.ruchy",
    "w230_cbrt_vol_11.ruchy",
    "w230_cbrt_vol_12.ruchy",
    "w230_cbrt_vol_13.ruchy",
    "w230_cbrt_vol_14.ruchy",
    "w230_cbrt_vol_15.ruchy",
    "w230_cbrt_vol_16.ruchy",
    "w230_cbrt_vol_17.ruchy",
    "w230_cbrt_vol_18.ruchy",
    "w230_cbrt_vol_19.ruchy",
    "w230_cbrt_vol_20.ruchy",
    "w230_cbrt_vol_21.ruchy",
    "w230_cbrt_vol_22.ruchy",
    "w230_cbrt_vol_23.ruchy",
    "w230_cbrt_vol_24.ruchy",
    "w230_cbrt_vol_25.ruchy",
    "w230_erf_cdf_01.ruchy",
    "w230_erf_cdf_02.ruchy",
    "w230_erf_cdf_03.ruchy",
    "w230_erf_cdf_04.ruchy",
    "w230_erf_cdf_05.ruchy",
    "w230_erf_cdf_06.ruchy",
    "w230_erf_cdf_07.ruchy",
    "w230_erf_cdf_08.ruchy",
    "w230_erf_cdf_09.ruchy",
    "w230_erf_cdf_10.ruchy",
    "w230_erf_cdf_11.ruchy",
    "w230_erf_cdf_12.ruchy",
    "w230_erf_cdf_13.ruchy",
    "w230_erf_cdf_14.ruchy",
    "w230_erf_cdf_15.ruchy",
    "w230_erf_cdf_16.ruchy",
    "w230_erf_cdf_17.ruchy",
    "w230_erf_cdf_18.ruchy",
    "w230_erf_cdf_19.ruchy",
    "w230_erf_cdf_20.ruchy",
    "w230_erf_cdf_21.ruchy",
    "w230_erf_cdf_22.ruchy",
    "w230_erf_cdf_23.ruchy",
    "w230_erf_cdf_24.ruchy",
    "w230_erf_cdf_25.ruchy",
    "w230_exp2_midi_01.ruchy",
    "w230_exp2_midi_02.ruchy",
    "w230_exp2_midi_03.ruchy",
    "w230_exp2_midi_04.ruchy",
    "w230_exp2_midi_05.ruchy",
    "w230_exp2_midi_06.ruchy",
    "w230_exp2_midi_07.ruchy",
    "w230_exp2_midi_08.ruchy",
    "w230_exp2_midi_09.ruchy",
    "w230_exp2_midi_10.ruchy",
    "w230_exp2_midi_11.ruchy",
    "w230_exp2_midi_12.ruchy",
    "w230_exp2_midi_13.ruchy",
    "w230_exp2_midi_14.ruchy",
    "w230_exp2_midi_15.ruchy",
    "w230_exp2_midi_16.ruchy",
    "w230_exp2_midi_17.ruchy",
    "w230_exp2_midi_18.ruchy",
    "w230_exp2_midi_19.ruchy",
    "w230_exp2_midi_20.ruchy",
    "w230_exp2_midi_21.ruchy",
    "w230_exp2_midi_22.ruchy",
    "w230_exp2_midi_23.ruchy",
    "w230_exp2_midi_24.ruchy",
    "w230_gelu_sim_01.ruchy",
    "w230_gelu_sim_02.ruchy",
    "w230_gelu_sim_03.ruchy",
    "w230_gelu_sim_04.ruchy",
    "w230_gelu_sim_05.ruchy",
    "w230_gelu_sim_06.ruchy",
    "w230_gelu_sim_07.ruchy",
    "w230_gelu_sim_08.ruchy",
    "w230_gelu_sim_09.ruchy",
    "w230_gelu_sim_10.ruchy",
    "w230_gelu_sim_11.ruchy",
    "w230_gelu_sim_12.ruchy",
    "w230_gelu_sim_13.ruchy",
    "w230_gelu_sim_14.ruchy",
    "w230_gelu_sim_15.ruchy",
    "w230_gelu_sim_16.ruchy",
    "w230_gelu_sim_17.ruchy",
    "w230_gelu_sim_18.ruchy",
    "w230_gelu_sim_19.ruchy",
    "w230_gelu_sim_20.ruchy",
    "w230_gelu_sim_21.ruchy",
    "w230_gelu_sim_22.ruchy",
    "w230_gelu_sim_23.ruchy",
    "w230_gelu_sim_24.ruchy",
    "w230_gelu_sim_25.ruchy",
];

const YAMLS: [&str; 25] = [
    "ml_gelu_erf_01.yaml",
    "ml_gelu_erf_02.yaml",
    "ml_gelu_erf_03.yaml",
    "ml_gelu_erf_04.yaml",
    "ml_gelu_erf_05.yaml",
    "ml_gelu_erf_06.yaml",
    "ml_gelu_erf_07.yaml",
    "ml_gelu_erf_08.yaml",
    "ml_gelu_erf_09.yaml",
    "ml_gelu_erf_10.yaml",
    "ml_gelu_erf_11.yaml",
    "ml_gelu_erf_12.yaml",
    "ml_gelu_erf_13.yaml",
    "sim_cbrt_exp2_01.yaml",
    "sim_cbrt_exp2_02.yaml",
    "sim_cbrt_exp2_03.yaml",
    "sim_cbrt_exp2_04.yaml",
    "sim_cbrt_exp2_05.yaml",
    "sim_cbrt_exp2_06.yaml",
    "sim_cbrt_exp2_07.yaml",
    "sim_cbrt_exp2_08.yaml",
    "sim_cbrt_exp2_09.yaml",
    "sim_cbrt_exp2_10.yaml",
    "sim_cbrt_exp2_11.yaml",
    "sim_cbrt_exp2_12.yaml",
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
fn wave230_25_yaml_modules_batch_baked_and_verified() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w230-yaml-{}", std::process::id()));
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
fn wave230_100_gaussian_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w230-sims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    for name in SIMS {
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
    let _ = std::fs::remove_dir_all(&dir);
}
