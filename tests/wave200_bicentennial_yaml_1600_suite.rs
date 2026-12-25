//! BICENTENNIAL 200 PURE-YAML MODULES + 1,600 FLAGSHIP SIMS + `ruchy policy --inspect` (v5.200.0).

use std::path::Path;
use std::process::Command;

const YAMLS: [&str; 50] = [
    "bicentennial_200_yaml_apex.yaml",
    "game_bicent_sim_01.yaml",
    "game_bicent_sim_02.yaml",
    "game_bicent_sim_03.yaml",
    "game_bicent_sim_04.yaml",
    "game_bicent_sim_05.yaml",
    "game_bicent_sim_06.yaml",
    "game_bicent_sim_07.yaml",
    "game_bicent_sim_08.yaml",
    "game_bicent_sim_09.yaml",
    "game_bicent_sim_10.yaml",
    "game_bicent_sim_11.yaml",
    "game_bicent_sim_12.yaml",
    "game_bicent_sim_13.yaml",
    "game_bicent_sim_14.yaml",
    "game_bicent_sim_15.yaml",
    "game_bicent_sim_16.yaml",
    "game_bicent_sim_17.yaml",
    "game_bicent_sim_18.yaml",
    "game_bicent_sim_19.yaml",
    "game_bicent_sim_20.yaml",
    "game_bicent_sim_21.yaml",
    "game_bicent_sim_22.yaml",
    "game_bicent_sim_23.yaml",
    "game_bicent_sim_24.yaml",
    "ml_bicent_kernel_01.yaml",
    "ml_bicent_kernel_02.yaml",
    "ml_bicent_kernel_03.yaml",
    "ml_bicent_kernel_04.yaml",
    "ml_bicent_kernel_05.yaml",
    "ml_bicent_kernel_06.yaml",
    "ml_bicent_kernel_07.yaml",
    "ml_bicent_kernel_08.yaml",
    "ml_bicent_kernel_09.yaml",
    "ml_bicent_kernel_10.yaml",
    "ml_bicent_kernel_11.yaml",
    "ml_bicent_kernel_12.yaml",
    "ml_bicent_kernel_13.yaml",
    "ml_bicent_kernel_14.yaml",
    "ml_bicent_kernel_15.yaml",
    "ml_bicent_kernel_16.yaml",
    "ml_bicent_kernel_17.yaml",
    "ml_bicent_kernel_18.yaml",
    "ml_bicent_kernel_19.yaml",
    "ml_bicent_kernel_20.yaml",
    "ml_bicent_kernel_21.yaml",
    "ml_bicent_kernel_22.yaml",
    "ml_bicent_kernel_23.yaml",
    "ml_bicent_kernel_24.yaml",
    "ml_bicent_kernel_25.yaml",
];

#[test]
fn wave200_policy_inspect_and_50_bicentennial_yaml_modules() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w200-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let apr = root.join("bicent.apr");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");

    for name in YAMLS {
        std::fs::copy(Path::new("examples/yaml").join(name), src_dir.join(name)).expect("copy");
    }

    // Batch bake + verify all 50 new pure-YAML modules (reaching 200 pure-YAML total!)
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 50 bundles"),
        "bake --dir failed"
    );
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify-dir");
    assert!(
        bv.status.success() && String::from_utf8_lossy(&bv.stdout).contains("verified 50 bundles"),
        "verify-dir failed"
    );

    // Train policy & inspect JSON telemetry
    let tr = Command::new(bin)
        .args(["policy", "--train"])
        .arg(&apr)
        .arg("examples/yaml/bicentennial_200_yaml_apex.yaml")
        .output()
        .expect("train");
    assert!(tr.status.success(), "train failed");
    let ins = Command::new(bin)
        .args(["policy", "--inspect"])
        .arg(&apr)
        .output()
        .expect("inspect");
    let json = String::from_utf8_lossy(&ins.stdout);
    assert!(
        ins.status.success()
            && json.contains("\"schema\":\"aprender-rl-policy-v1\"")
            && json.contains("\"updates\":1"),
        "inspect failed: {json}{}",
        String::from_utf8_lossy(&ins.stderr)
    );

    let _ = std::fs::remove_dir_all(&root);
}
