//! SESQUIMILLENNIAL 1,500-FLAGSHIP-SIM MILESTONE + 150 PURE-YAML MODULES + `ruchy run --policy` (v5.190.0).

use std::process::Command;

#[test]
fn wave190_run_with_policy_end_to_end_and_tamper_rejection() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w190-pol-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let apr = root.join("sovereign.apr");

    // 1. Train a real signed .apr policy
    let tr = Command::new(bin)
        .args(["policy", "--train"])
        .arg(&apr)
        .arg("examples/wasm/sesquimillennial_1500_sovereign.ruchy")
        .output()
        .expect("train");
    assert!(
        tr.status.success(),
        "train failed: {}",
        String::from_utf8_lossy(&tr.stderr)
    );

    // 2. Run with --policy and verify exact parity with --engine vm
    let vm_run = Command::new(bin)
        .args([
            "run",
            "--engine",
            "vm",
            "examples/wasm/sesquimillennial_1500_sovereign.ruchy",
        ])
        .output()
        .expect("run vm");
    let pol_run = Command::new(bin)
        .args(["run", "--policy"])
        .arg(&apr)
        .arg("examples/wasm/sesquimillennial_1500_sovereign.ruchy")
        .output()
        .expect("run --policy");
    assert!(
        pol_run.status.success(),
        "run --policy failed: {}",
        String::from_utf8_lossy(&pol_run.stderr)
    );
    assert_eq!(
        vm_run.stdout, pol_run.stdout,
        "run --policy output != vm output"
    );

    // 3. Also works on pure-YAML modules!
    let yaml_run = Command::new(bin)
        .args(["run", "--policy"])
        .arg(&apr)
        .arg("examples/yaml/game_spring_damp_01.yaml")
        .output()
        .expect("run --policy yaml");
    assert!(yaml_run.status.success(), "run --policy yaml failed");

    // 4. 1-byte tampered .apr must be refused by `ruchy run --policy`
    let mut bytes = std::fs::read(&apr).expect("read apr");
    bytes[0] ^= 0x01;
    std::fs::write(&apr, &bytes).expect("tamper apr");
    let bad = Command::new(bin)
        .args(["run", "--policy"])
        .arg(&apr)
        .arg("examples/wasm/sesquimillennial_1500_sovereign.ruchy")
        .output()
        .expect("run --policy tampered");
    assert!(
        !bad.status.success(),
        "tampered .apr must be rejected by run --policy"
    );

    let _ = std::fs::remove_dir_all(&root);
}
