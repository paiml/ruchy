//! Batch RL Policy Trainer (`--train-dir`), 140 Pure-YAML Modules & 1,400 Flagship Sims Suite (v5.180.0).

use std::path::Path;
use std::process::Command;

const YAMLS: [&str; 20] = [
    "game_wave_motion_01.yaml",
    "game_wave_motion_02.yaml",
    "game_wave_motion_03.yaml",
    "game_wave_motion_04.yaml",
    "game_wave_motion_05.yaml",
    "game_wave_motion_06.yaml",
    "game_wave_motion_07.yaml",
    "game_wave_motion_08.yaml",
    "game_wave_motion_09.yaml",
    "game_wave_motion_10.yaml",
    "rl_policy_score_01.yaml",
    "rl_policy_score_02.yaml",
    "rl_policy_score_03.yaml",
    "rl_policy_score_04.yaml",
    "rl_policy_score_05.yaml",
    "rl_policy_score_06.yaml",
    "rl_policy_score_07.yaml",
    "rl_policy_score_08.yaml",
    "rl_policy_score_09.yaml",
    "rl_policy_score_10.yaml",
];

#[test]
fn wave180_policy_train_dir_and_batch_bake_20_yaml_modules() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w180-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let empty_dir = root.join("empty");
    let apr = root.join("corpus.apr");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir src");
    std::fs::create_dir_all(&empty_dir).expect("mkdir empty");

    // Anti-vacuity: empty dir must be refused
    let empty = Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&apr)
        .arg(&empty_dir)
        .output()
        .expect("train-dir empty");
    assert!(!empty.status.success(), "empty dir must be refused");

    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }

    // Train RL policy over all 20 new pure-YAML modules in one command
    let tr = Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&apr)
        .arg(&src_dir)
        .output()
        .expect("train-dir");
    assert!(
        tr.status.success() && String::from_utf8_lossy(&tr.stdout).contains("trained=20"),
        "train-dir failed: {}{}",
        String::from_utf8_lossy(&tr.stdout),
        String::from_utf8_lossy(&tr.stderr)
    );
    let ver = Command::new(bin)
        .args(["policy", "--verify"])
        .arg(&apr)
        .output()
        .expect("verify");
    assert!(ver.status.success(), "policy verify failed");

    // Batch bake + batch verify all 20 YAML modules
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(bk.status.success(), "bake --dir failed");
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify-dir");
    assert!(bv.status.success(), "verify-dir failed");

    let _ = std::fs::remove_dir_all(&root);
}
