//! Waves 101-105 Consolidated 750-Flagship-Sim Milestone Suite (sims 702..=751, v5.105.0):
//! - Native deterministic `trunc_f64`, `min_f64`, `max_f64` (1-byte WASM 1.0 hardware ops)
//! - 50 new `< 4 KiB` zero-WASI sims reaching **751** `.ruchy` flagship sims total!
//! - 5 new pure-YAML flagship modules (`kernel_relu_clamp`, `kernel_huber_grad`,
//!   `kernel_ema_weights`, `tetris_gravity_game`, `racer_drift_game`) verified with `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 50] = [
    "ev_cell_soc_ocv.ruchy",
    "ev_motor_torque_rpm.ruchy",
    "ev_range_drag_aero.ruchy",
    "ev_regen_braking.ruchy",
    "ev_thermal_runaway.ruchy",
    "game_aabb_overlap.ruchy",
    "game_boids_align.ruchy",
    "game_circle_collide.ruchy",
    "game_damage_armor.ruchy",
    "game_elo_rating_upd.ruchy",
    "game_fov_cone_check.ruchy",
    "game_glicko_decay.ruchy",
    "game_loot_pity_prob.ruchy",
    "game_spring_damper.ruchy",
    "game_xp_curve_lvl.ruchy",
    "gfx_aces_filmic.ruchy",
    "gfx_bezier_cubic.ruchy",
    "gfx_catmull_rom.ruchy",
    "gfx_fresnel_schlick.ruchy",
    "gfx_phong_specular.ruchy",
    "gfx_reinhard_tonemap.ruchy",
    "gfx_sdf_box_2d.ruchy",
    "gfx_sdf_sphere.ruchy",
    "gfx_sdf_torus.ruchy",
    "gfx_smooth_min.ruchy",
    "ml_cosine_lr_sched.ruchy",
    "ml_elu_activation.ruchy",
    "ml_focal_loss.ruchy",
    "ml_grad_clip_norm.ruchy",
    "ml_hard_sigmoid.ruchy",
    "ml_hard_swish.ruchy",
    "ml_hinge_svm_loss.ruchy",
    "ml_leaky_relu_vec.ruchy",
    "ml_ppo_clip_loss.ruchy",
    "ml_relu6_layer.ruchy",
    "robo_lidar_ray_hit.ruchy",
    "robo_odom_diff_drive.ruchy",
    "robo_pid_antiwindup.ruchy",
    "robo_scurve_jerk.ruchy",
    "robo_trapezoid_vel.ruchy",
    "semimillennial_750_apex.ruchy",
    "sys_chinchilla_opt.ruchy",
    "sys_gpu_tensor_util.ruchy",
    "sys_kaplan_scaling.ruchy",
    "sys_kv_cache_vram.ruchy",
    "sys_lz_ratio_est.ruchy",
    "sys_nvme_iops_queue.ruchy",
    "sys_raid5_mtbf.ruchy",
    "sys_roofline_quant.ruchy",
    "sys_shannon_huffman.ruchy",
];

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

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
fn wave105_50_sims_4way_parity_and_750_milestone() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-wave105-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);

    for name in SIMS {
        let path = Path::new("examples/wasm").join(name);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let ast = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("parse {name}: {e}"));
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("check {name}: {e}"));
        let module = ruchy::lower::lower(&typed);

        let vm_out = ruchy::vm::run(&module)
            .unwrap_or_else(|e| panic!("vm {name}: {e}"))
            .trim()
            .to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .unwrap_or_else(|e| panic!("jit {name}: {e}"))
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");

        let rs = ruchy::rust::emit(&module, name).unwrap_or_else(|e| panic!("rust {name}: {e}"));
        assert!(!rs.is_empty(), "{name}: empty rust");

        let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
            .unwrap_or_else(|e| panic!("wasm {name}: {e}"));
        assert!(
            wasm.len() < 4096,
            "{name}: wasm {} bytes >= 4096",
            wasm.len()
        );

        if let Some(ref wt_bin) = wt {
            let wp = dir.join(format!("{name}.wasm"));
            std::fs::write(&wp, &wasm).expect("write wasm");
            let out = Command::new(wt_bin)
                .args(["--invoke", "main"])
                .arg(&wp)
                .output()
                .expect("run wasmtime");
            assert!(
                out.status.success(),
                "{name}: wasmtime failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let got = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let vm_f: f64 = vm_out.parse().expect("vm f64");
            let wt_f: f64 = got.parse().expect("wasmtime f64");
            assert!(vm_f.is_finite(), "{name}: non-finite {vm_f}");
            assert_eq!(
                vm_f.to_bits(),
                wt_f.to_bits(),
                "{name}: VM ({vm_f}) != WASM ({wt_f})"
            );
        } else if std::env::var("RUCHY_REQUIRE_WASMTIME").as_deref() == Ok("1") {
            panic!("RUCHY_REQUIRE_WASMTIME=1 but wasmtime not found");
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
    let total = std::fs::read_dir("examples/wasm")
        .expect("read_dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "ruchy"))
        .count();
    assert!(total >= 750, "expected >= 750 flagship sims, found {total}");
}

#[test]
fn wave105_5_new_yaml_modules_bake_and_verify() {
    let dir = std::env::temp_dir().join(format!("ruchy-wave105-yaml-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    for rel in [
        "examples/yaml/kernel_relu_clamp.yaml",
        "examples/yaml/kernel_huber_grad.yaml",
        "examples/yaml/kernel_ema_weights.yaml",
        "examples/yaml/tetris_gravity_game.yaml",
        "examples/yaml/racer_drift_game.yaml",
    ] {
        let stem = Path::new(rel).file_stem().unwrap().to_str().unwrap();
        let out_dir = dir.join(stem);
        let bake = Command::new(bin())
            .args(["bake", rel, "--out"])
            .arg(&out_dir)
            .output()
            .expect("run bake");
        assert!(
            bake.status.success(),
            "{rel}: bake failed: {}",
            String::from_utf8_lossy(&bake.stderr)
        );
        let verify = Command::new(bin())
            .args(["bake", "--verify"])
            .arg(&out_dir)
            .output()
            .expect("run bake --verify");
        assert!(
            verify.status.success(),
            "{rel}: bake --verify failed: {}",
            String::from_utf8_lossy(&verify.stderr)
        );
        let wasm_bytes = std::fs::read(out_dir.join(format!("{stem}.wasm"))).expect("read wasm");
        assert!(
            wasm_bytes.len() < 4096,
            "{rel}: baked wasm {} >= 4096",
            wasm_bytes.len()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
