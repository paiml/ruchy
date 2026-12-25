//! Phase 5B — Closed-loop `dim=4` RL Policy v2 integration gate across a mixed
//! loop-heavy (`corpus/loop.ruchy`) + pure-YAML (`sovereign_attention_head.yaml`,
//! `sovereign_lora_block.yaml`, `sovereign_paddle_game.yaml`) workload.

use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn phase5b_dim4_policy_closed_loop_train_eval_diff_promote_and_run() {
    let tmp = std::env::temp_dir().join("ruchy_phase5b_closed_loop");
    let _ = std::fs::remove_dir_all(&tmp);
    let mix = tmp.join("mix");
    std::fs::create_dir_all(&mix).expect("mkdir mix");

    for src in [
        "examples/yaml/sovereign_paddle_game.yaml",
        "examples/yaml/sovereign_lander_game.yaml",
        "examples/yaml/sovereign_lora_block.yaml",
        "examples/yaml/sovereign_attention_head.yaml",
    ] {
        let name = std::path::Path::new(src).file_name().unwrap();
        std::fs::copy(src, mix.join(name)).expect("copy yaml");
    }

    let base_apr = tmp.join("base.apr");
    let cand_apr = tmp.join("cand.apr");

    // 1. Seed baseline dim=4 policy on 1 file
    assert!(Command::new(ruchy_bin())
        .args([
            "policy",
            "--train",
            base_apr.to_str().unwrap(),
            "examples/yaml/sovereign_paddle_game.yaml",
        ])
        .output()
        .expect("train base")
        .status
        .success());

    // 2. Train candidate dim=4 policy across the full 4-file pure-YAML showcase dir
    let td = Command::new(ruchy_bin())
        .args([
            "policy",
            "--train-dir",
            cand_apr.to_str().unwrap(),
            mix.to_str().unwrap(),
        ])
        .output()
        .expect("train-dir");
    assert!(
        td.status.success(),
        "train-dir: {}",
        String::from_utf8_lossy(&td.stderr)
    );

    // 3. --eval confirms 4/4 Stage-A parity
    let ev = Command::new(ruchy_bin())
        .args([
            "policy",
            "--eval",
            cand_apr.to_str().unwrap(),
            mix.to_str().unwrap(),
        ])
        .output()
        .expect("eval");
    assert!(ev.status.success());
    let ev_j = ruchy::json::read(&String::from_utf8_lossy(&ev.stdout)).expect("eval json");
    assert!(matches!(
        ev_j.get("evaluated"),
        Some(ruchy::json::Json::Int(4))
    ));
    assert!(matches!(
        ev_j.get("parity_ok"),
        Some(ruchy::json::Json::Int(4))
    ));

    // 4. --diff and --promote succeed cleanly
    assert!(Command::new(ruchy_bin())
        .args([
            "policy",
            "--diff",
            base_apr.to_str().unwrap(),
            cand_apr.to_str().unwrap(),
        ])
        .output()
        .expect("diff")
        .status
        .success());

    assert!(Command::new(ruchy_bin())
        .args([
            "policy",
            "--promote",
            base_apr.to_str().unwrap(),
            cand_apr.to_str().unwrap(),
            mix.to_str().unwrap(),
        ])
        .output()
        .expect("promote")
        .status
        .success());

    // 5. `ruchy run --policy` matches `ruchy run --engine vm` on sovereign_attention_head.yaml
    let vm = Command::new(ruchy_bin())
        .args([
            "run",
            "--engine",
            "vm",
            "examples/yaml/sovereign_attention_head.yaml",
        ])
        .output()
        .expect("vm");
    let pol = Command::new(ruchy_bin())
        .args([
            "run",
            "--policy",
            cand_apr.to_str().unwrap(),
            "examples/yaml/sovereign_attention_head.yaml",
        ])
        .output()
        .expect("run --policy");
    assert!(vm.status.success() && pol.status.success());
    assert_eq!(vm.stdout, pol.stdout, "run --policy != vm stdout");

    let _ = std::fs::remove_dir_all(&tmp);
}
