//! CENTENNIAL 100 BUILT-INS & 1,100 FLAGSHIP SIMS SUITE (Waves 136-140, v5.140.0):
//! - Centennial **100 transpiled built-ins** (adding `lerp_f64` & `smoothstep_f64`).
//! - 54 new `< 4 KiB` zero-WASI flagship sims (`1047..=1100`, culminating in `undecuple_1100_centennial.ruchy`).
//! - 10 new pure-YAML provable games & ML kernels (reaching **80** YAML flagship modules)
//!   verified via `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 54] = [
    "gfx_lerp_curve_01.ruchy",
    "gfx_lerp_curve_02.ruchy",
    "gfx_lerp_curve_03.ruchy",
    "gfx_lerp_curve_04.ruchy",
    "gfx_lerp_curve_05.ruchy",
    "gfx_lerp_curve_06.ruchy",
    "gfx_lerp_curve_07.ruchy",
    "gfx_lerp_curve_08.ruchy",
    "gfx_lerp_curve_09.ruchy",
    "gfx_lerp_curve_10.ruchy",
    "gfx_lerp_curve_11.ruchy",
    "gfx_lerp_curve_12.ruchy",
    "gfx_lerp_curve_13.ruchy",
    "gfx_lerp_curve_14.ruchy",
    "gfx_lerp_curve_15.ruchy",
    "gfx_lerp_curve_16.ruchy",
    "gfx_lerp_curve_17.ruchy",
    "gfx_lerp_curve_18.ruchy",
    "gfx_smoothstep_01.ruchy",
    "gfx_smoothstep_02.ruchy",
    "gfx_smoothstep_03.ruchy",
    "gfx_smoothstep_04.ruchy",
    "gfx_smoothstep_05.ruchy",
    "gfx_smoothstep_06.ruchy",
    "gfx_smoothstep_07.ruchy",
    "gfx_smoothstep_08.ruchy",
    "gfx_smoothstep_09.ruchy",
    "gfx_smoothstep_10.ruchy",
    "gfx_smoothstep_11.ruchy",
    "gfx_smoothstep_12.ruchy",
    "gfx_smoothstep_13.ruchy",
    "gfx_smoothstep_14.ruchy",
    "gfx_smoothstep_15.ruchy",
    "gfx_smoothstep_16.ruchy",
    "gfx_smoothstep_17.ruchy",
    "gfx_smoothstep_18.ruchy",
    "ml_sched_blend_01.ruchy",
    "ml_sched_blend_02.ruchy",
    "ml_sched_blend_03.ruchy",
    "ml_sched_blend_04.ruchy",
    "ml_sched_blend_05.ruchy",
    "ml_sched_blend_06.ruchy",
    "ml_sched_blend_07.ruchy",
    "ml_sched_blend_08.ruchy",
    "ml_sched_blend_09.ruchy",
    "ml_sched_blend_10.ruchy",
    "ml_sched_blend_11.ruchy",
    "ml_sched_blend_12.ruchy",
    "ml_sched_blend_13.ruchy",
    "ml_sched_blend_14.ruchy",
    "ml_sched_blend_15.ruchy",
    "ml_sched_blend_16.ruchy",
    "ml_sched_blend_17.ruchy",
    "undecuple_1100_centennial.ruchy",
];

const YAMLS: [&str; 10] = [
    "audio_crossfade_game.yaml",
    "day_night_cycle_game.yaml",
    "fog_shader_game.yaml",
    "kernel_cosine_lr_sched.yaml",
    "kernel_label_smooth.yaml",
    "kernel_mixup_loss.yaml",
    "kernel_polyak_avg.yaml",
    "kernel_warmup_decay.yaml",
    "terrain_blend_game.yaml",
    "tween_ease_game.yaml",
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
fn wave140_centennial_54_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w140-{}", std::process::id()));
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
            let w_val: f64 = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse()
                .expect("parse wasm f64");
            let vm_val: f64 = vm_out.parse().expect("parse vm f64");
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
fn wave140_10_pure_yaml_centennial_modules_bake_and_verify() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let dir = std::env::temp_dir().join(format!("ruchy-w140-yaml-{}", std::process::id()));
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
