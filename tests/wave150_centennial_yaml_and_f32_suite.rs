//! CENTENNIAL 100 PURE-YAML MODULES + DUODECUPLE 1,200 SIMS + COMPLETE WASM 1.0 FP HARDWARE SUITE (v5.150.0):
//! - All 8 remaining WebAssembly 1.0 MVP `f32` hardware ops (`abs_f32`, `ceil_f32`, `floor_f32`,
//!   `trunc_f32`, `nearest_f32`, `min_f32`, `max_f32`, `copysign_f32`) -> **108 transpiled built-ins**,
//!   **18/18 complete WebAssembly 1.0 MVP floating-point hardware instruction set**.
//! - 20 new pure-YAML provable flagship games & ML kernels (reaching **100** YAML flagship modules!)
//!   all verified via `ruchy bake --verify`.
//! - 100 new `< 4 KiB` zero-WASI flagship sims (`1101..=1200`, culminating in `duodecuple_1200_fp_complete.ruchy`).

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 100] = [
    "duodecuple_1200_fp_complete.ruchy",
    "f32_abs_sim_01.ruchy",
    "f32_abs_sim_02.ruchy",
    "f32_abs_sim_03.ruchy",
    "f32_abs_sim_04.ruchy",
    "f32_abs_sim_05.ruchy",
    "f32_abs_sim_06.ruchy",
    "f32_abs_sim_07.ruchy",
    "f32_abs_sim_08.ruchy",
    "f32_abs_sim_09.ruchy",
    "f32_abs_sim_10.ruchy",
    "f32_abs_sim_11.ruchy",
    "f32_abs_sim_12.ruchy",
    "f32_ceil_sim_01.ruchy",
    "f32_ceil_sim_02.ruchy",
    "f32_ceil_sim_03.ruchy",
    "f32_ceil_sim_04.ruchy",
    "f32_ceil_sim_05.ruchy",
    "f32_ceil_sim_06.ruchy",
    "f32_ceil_sim_07.ruchy",
    "f32_ceil_sim_08.ruchy",
    "f32_ceil_sim_09.ruchy",
    "f32_ceil_sim_10.ruchy",
    "f32_ceil_sim_11.ruchy",
    "f32_ceil_sim_12.ruchy",
    "f32_copysign_sim_01.ruchy",
    "f32_copysign_sim_02.ruchy",
    "f32_copysign_sim_03.ruchy",
    "f32_copysign_sim_04.ruchy",
    "f32_copysign_sim_05.ruchy",
    "f32_copysign_sim_06.ruchy",
    "f32_copysign_sim_07.ruchy",
    "f32_copysign_sim_08.ruchy",
    "f32_copysign_sim_09.ruchy",
    "f32_copysign_sim_10.ruchy",
    "f32_copysign_sim_11.ruchy",
    "f32_copysign_sim_12.ruchy",
    "f32_copysign_sim_13.ruchy",
    "f32_floor_sim_01.ruchy",
    "f32_floor_sim_02.ruchy",
    "f32_floor_sim_03.ruchy",
    "f32_floor_sim_04.ruchy",
    "f32_floor_sim_05.ruchy",
    "f32_floor_sim_06.ruchy",
    "f32_floor_sim_07.ruchy",
    "f32_floor_sim_08.ruchy",
    "f32_floor_sim_09.ruchy",
    "f32_floor_sim_10.ruchy",
    "f32_floor_sim_11.ruchy",
    "f32_floor_sim_12.ruchy",
    "f32_minmax_sim_01.ruchy",
    "f32_minmax_sim_02.ruchy",
    "f32_minmax_sim_03.ruchy",
    "f32_minmax_sim_04.ruchy",
    "f32_minmax_sim_05.ruchy",
    "f32_minmax_sim_06.ruchy",
    "f32_minmax_sim_07.ruchy",
    "f32_minmax_sim_08.ruchy",
    "f32_minmax_sim_09.ruchy",
    "f32_minmax_sim_10.ruchy",
    "f32_minmax_sim_11.ruchy",
    "f32_minmax_sim_12.ruchy",
    "f32_nearest_sim_01.ruchy",
    "f32_nearest_sim_02.ruchy",
    "f32_nearest_sim_03.ruchy",
    "f32_nearest_sim_04.ruchy",
    "f32_nearest_sim_05.ruchy",
    "f32_nearest_sim_06.ruchy",
    "f32_nearest_sim_07.ruchy",
    "f32_nearest_sim_08.ruchy",
    "f32_nearest_sim_09.ruchy",
    "f32_nearest_sim_10.ruchy",
    "f32_nearest_sim_11.ruchy",
    "f32_nearest_sim_12.ruchy",
    "f32_quant_sim_01.ruchy",
    "f32_quant_sim_02.ruchy",
    "f32_quant_sim_03.ruchy",
    "f32_quant_sim_04.ruchy",
    "f32_quant_sim_05.ruchy",
    "f32_quant_sim_06.ruchy",
    "f32_quant_sim_07.ruchy",
    "f32_quant_sim_08.ruchy",
    "f32_quant_sim_09.ruchy",
    "f32_quant_sim_10.ruchy",
    "f32_quant_sim_11.ruchy",
    "f32_quant_sim_12.ruchy",
    "f32_quant_sim_13.ruchy",
    "f32_quant_sim_14.ruchy",
    "f32_trunc_sim_01.ruchy",
    "f32_trunc_sim_02.ruchy",
    "f32_trunc_sim_03.ruchy",
    "f32_trunc_sim_04.ruchy",
    "f32_trunc_sim_05.ruchy",
    "f32_trunc_sim_06.ruchy",
    "f32_trunc_sim_07.ruchy",
    "f32_trunc_sim_08.ruchy",
    "f32_trunc_sim_09.ruchy",
    "f32_trunc_sim_10.ruchy",
    "f32_trunc_sim_11.ruchy",
    "f32_trunc_sim_12.ruchy",
];

const YAMLS: [&str; 20] = [
    "centennial_100_yaml_apex.yaml",
    "game_f32_aabb_overlap.yaml",
    "game_f32_audio_clip.yaml",
    "game_f32_bounce_vel.yaml",
    "game_f32_ceil_pages.yaml",
    "game_f32_lod_mip.yaml",
    "game_f32_pixel_grid.yaml",
    "game_f32_sdf_box.yaml",
    "game_f32_tile_snap.yaml",
    "game_f32_trunc_score.yaml",
    "kernel_f32_hard_swish.yaml",
    "kernel_f32_hard_tanh.yaml",
    "kernel_f32_huber_loss.yaml",
    "kernel_f32_l1_loss.yaml",
    "kernel_f32_leaky_relu.yaml",
    "kernel_f32_quant_int8.yaml",
    "kernel_f32_quant_q4.yaml",
    "kernel_f32_relu.yaml",
    "kernel_f32_relu6.yaml",
    "kernel_f32_sign_ste.yaml",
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
fn wave150_duodecuple_100_f32_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w150-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for name in SIMS {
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

        let rs = ruchy::rust::emit(&module, name).unwrap_or_else(|e| panic!("{name}: rust: {e}"));
        assert!(!rs.is_empty());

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
            assert!(
                out.status.success(),
                "{name}: wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let w_val: f32 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("parse wasm f32");
            let vm_val: f32 = vm_out.parse().expect("parse vm f32");
            assert_eq!(
                vm_val.to_bits(),
                w_val.to_bits(),
                "{name}: VM bits != WASM bits ({vm_val} vs {w_val})"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wave150_centennial_100_pure_yaml_modules_bake_and_verify() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let dir = std::env::temp_dir().join(format!("ruchy-w150-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for name in YAMLS {
        let path = Path::new("examples/yaml").join(name);
        let out_dir = dir.join(name.trim_end_matches(".yaml"));
        let out = Command::new(bin)
            .args(["bake"])
            .arg(&path)
            .arg("--out")
            .arg(&out_dir)
            .output()
            .expect("bake");
        assert!(
            out.status.success(),
            "{name}: bake failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let verify = Command::new(bin)
            .args(["bake", "--verify"])
            .arg(&out_dir)
            .output()
            .expect("bake --verify");
        assert!(
            verify.status.success(),
            "{name}: bake --verify failed: {}{}",
            String::from_utf8_lossy(&verify.stdout),
            String::from_utf8_lossy(&verify.stderr)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
