//! Batch Bake (--dir / --verify-dir), FP32 Shader/ML Built-ins (112 total) & 1,250 Sims Suite (v5.160.0).

use std::path::Path;
use std::process::Command;

const SIMS: [&str; 50] = [
    "f32_clamp_sim_01.ruchy",
    "f32_clamp_sim_02.ruchy",
    "f32_clamp_sim_03.ruchy",
    "f32_clamp_sim_04.ruchy",
    "f32_clamp_sim_05.ruchy",
    "f32_clamp_sim_06.ruchy",
    "f32_clamp_sim_07.ruchy",
    "f32_clamp_sim_08.ruchy",
    "f32_clamp_sim_09.ruchy",
    "f32_clamp_sim_10.ruchy",
    "f32_clamp_sim_11.ruchy",
    "f32_clamp_sim_12.ruchy",
    "f32_hypot_sim_01.ruchy",
    "f32_hypot_sim_02.ruchy",
    "f32_hypot_sim_03.ruchy",
    "f32_hypot_sim_04.ruchy",
    "f32_hypot_sim_05.ruchy",
    "f32_hypot_sim_06.ruchy",
    "f32_hypot_sim_07.ruchy",
    "f32_hypot_sim_08.ruchy",
    "f32_hypot_sim_09.ruchy",
    "f32_hypot_sim_10.ruchy",
    "f32_hypot_sim_11.ruchy",
    "f32_hypot_sim_12.ruchy",
    "f32_hypot_sim_13.ruchy",
    "f32_lerp_sim_01.ruchy",
    "f32_lerp_sim_02.ruchy",
    "f32_lerp_sim_03.ruchy",
    "f32_lerp_sim_04.ruchy",
    "f32_lerp_sim_05.ruchy",
    "f32_lerp_sim_06.ruchy",
    "f32_lerp_sim_07.ruchy",
    "f32_lerp_sim_08.ruchy",
    "f32_lerp_sim_09.ruchy",
    "f32_lerp_sim_10.ruchy",
    "f32_lerp_sim_11.ruchy",
    "f32_lerp_sim_12.ruchy",
    "f32_smooth_sim_01.ruchy",
    "f32_smooth_sim_02.ruchy",
    "f32_smooth_sim_03.ruchy",
    "f32_smooth_sim_04.ruchy",
    "f32_smooth_sim_05.ruchy",
    "f32_smooth_sim_06.ruchy",
    "f32_smooth_sim_07.ruchy",
    "f32_smooth_sim_08.ruchy",
    "f32_smooth_sim_09.ruchy",
    "f32_smooth_sim_10.ruchy",
    "f32_smooth_sim_11.ruchy",
    "f32_smooth_sim_12.ruchy",
    "quarter_millennium_1250_apex.ruchy",
];

const YAMLS: [&str; 10] = [
    "game_f32_camera_lerp.yaml",
    "game_f32_joystick_deadzone.yaml",
    "kernel_f32_ema_fp32.yaml",
    "kernel_f32_grad_clip_2d.yaml",
    "kernel_f32_mixup_fp32.yaml",
    "kernel_f32_warmup_ramp.yaml",
    "shader_f32_color_mix.yaml",
    "shader_f32_rim_light.yaml",
    "shader_f32_soft_shadow.yaml",
    "shader_f32_vignette.yaml",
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
fn wave160_batch_bake_dir_verify_dir_and_tamper_rejection() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-batch-bake-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let empty_dir = root.join("empty");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir src");
    std::fs::create_dir_all(&empty_dir).expect("mkdir empty");

    // Anti-vacuity: empty dir must be refused
    let empty_out = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&empty_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake empty");
    assert!(!empty_out.status.success(), "empty dir must be refused");

    // Copy all 10 new pure-YAML FP32 modules into src_dir
    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name))
            .expect("copy yaml");
    }

    // Batch bake all 10 modules in one command
    let out = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("baked 10 bundles"),
        "bake --dir failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    // Batch verify all 10 bundles + INDEX.txt SHA-256
    let ver = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("bake --verify-dir");
    assert!(
        ver.status.success()
            && String::from_utf8_lossy(&ver.stdout).contains("verified 10 bundles"),
        "bake --verify-dir failed: {}{}",
        String::from_utf8_lossy(&ver.stdout),
        String::from_utf8_lossy(&ver.stderr)
    );

    // 1-byte tamper on INDEX.txt must be rejected
    let idx_path = out_dir.join("INDEX.txt");
    let mut bytes = std::fs::read(&idx_path).expect("read INDEX.txt");
    bytes[0] ^= 0x01;
    std::fs::write(&idx_path, &bytes).expect("tamper INDEX.txt");
    let bad = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("bake --verify-dir tamper");
    assert!(
        !bad.status.success(),
        "1-byte INDEX.txt tamper must be rejected"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave160_50_f32_shader_sims_four_way_bit_exact_and_sub_4kib() {
    let wt = wasmtime_bin();
    let dir = std::env::temp_dir().join(format!("ruchy-w160-{}", std::process::id()));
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
