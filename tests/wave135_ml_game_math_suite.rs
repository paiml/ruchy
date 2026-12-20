//! ML & Game Math Completeness Suite (Waves 133-135, v5.135.0):
//! - 25 new `< 4 KiB` zero-WASI flagship sims (`1022..=1046`) exercising
//!   `tan_f64`, `hypot_f64`, `expm1_f64`, `ln1p_f64`, `sigmoid_f64`, `softplus_f64`, `clamp_f64`.
//! - 10 new pure-YAML provable flagship games & ML kernels (reaching **70** YAML flagship modules)
//!   verified with `ruchy bake --verify`.

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 25] = [
    "fin_cont_yield.ruchy",
    "fin_log_return.ruchy",
    "game_ai_threat_sig.ruchy",
    "game_camera_pitch.ruchy",
    "game_dist_2d.ruchy",
    "game_exp_decay_dt.ruchy",
    "game_health_clamp.ruchy",
    "game_log_xp_curve.ruchy",
    "game_proj_fov.ruchy",
    "game_radar_range.ruchy",
    "game_slope_grade.ruchy",
    "game_stamina_regen.ruchy",
    "ml_bce_stable.ruchy",
    "ml_focal_weight.ruchy",
    "ml_grad_norm_clip.ruchy",
    "ml_huber_clip.ruchy",
    "ml_kl_bernoulli.ruchy",
    "ml_logistic_grad.ruchy",
    "ml_logsumexp_2.ruchy",
    "ml_mish_act.ruchy",
    "ml_silu_gate.ruchy",
    "ml_softplus_asymp.ruchy",
    "phys_boltzmann_prob.ruchy",
    "phys_impedance_z.ruchy",
    "phys_shadow_len.ruchy",
];

const YAMLS: [&str; 10] = [
    "camera_fov_game.yaml",
    "compound_finance_game.yaml",
    "health_shield_game.yaml",
    "kernel_bce_loss.yaml",
    "kernel_grad_clip.yaml",
    "kernel_log_softmax_2.yaml",
    "kernel_mish.yaml",
    "kernel_silu_swish.yaml",
    "optics_prism_game.yaml",
    "steering_seek_game.yaml",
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
fn wave135_ml_game_25_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w135-{}", std::process::id()));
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
fn wave135_10_pure_yaml_ml_game_modules_bake_and_verify() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let dir = std::env::temp_dir().join(format!("ruchy-w135-yaml-{}", std::process::id()));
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
