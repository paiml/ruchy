//! Batch Bake (--dir / --verify-dir), FP32 Shader/ML Built-ins (112 total) & 1,250 Sims Suite (v5.160.0).

use std::path::Path;
use std::process::Command;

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
