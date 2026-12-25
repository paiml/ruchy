//! GRAND MILLENNIAL v5.1000.0 SOVEREIGN GATE:
//! Exhaustively parses & type-checks EVERY pure-YAML module in `examples/yaml/` (1,001+ files)
//! and verifies the full closed-loop RL + batch-bake CI seed pipeline end-to-end.

use std::path::Path;
use std::process::Command;

#[test]
fn wave1000_all_1001_pure_yaml_modules_parse_and_typecheck_cleanly() {
    let mut files: Vec<_> = std::fs::read_dir("examples/yaml")
        .expect("read examples/yaml")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("yaml"))
        .collect();
    files.sort();
    assert!(
        files.len() >= 1000,
        "expected >= 1000 YAML modules, got {}",
        files.len()
    );
    for path in &files {
        let src = std::fs::read_to_string(path).expect("read yaml");
        let ast = ruchy::yaml::parse(&src)
            .unwrap_or_else(|e| panic!("{}: yaml parse failed: {e}", path.display()));
        ruchy::check::check(&ast)
            .unwrap_or_else(|e| panic!("{}: type check failed: {e}", path.display()));
    }
}

#[test]
fn wave1000_ci_rl_seed_pipeline_train_promote_and_bake_stats() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w1000-ci-{}", std::process::id()));
    let seed = root.join("rl-seed");
    let baked = root.join("rl-baked");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&seed).expect("mkdir seed");

    let seed_files = [
        "kernel_silu_swish.yaml",
        "kernel_mish.yaml",
        "kernel_bce_loss.yaml",
        "kernel_f32_relu.yaml",
        "yaml_quin_game_001.yaml",
        "yaml_quin_kernel_001.yaml",
    ];
    for name in seed_files {
        std::fs::copy(Path::new("examples/yaml").join(name), seed.join(name)).expect("copy");
    }

    let base_apr = root.join("baseline.apr");
    let cand_apr = root.join("aprender-tuner.apr");
    assert!(Command::new(bin)
        .args(["policy", "--train"])
        .arg(&base_apr)
        .arg(seed.join("kernel_silu_swish.yaml"))
        .status()
        .expect("train base")
        .success());
    std::fs::copy(&base_apr, &cand_apr).expect("copy base");
    assert!(Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&cand_apr)
        .arg(&seed)
        .status()
        .expect("train-dir")
        .success());
    let prom = Command::new(bin)
        .args(["policy", "--promote"])
        .arg(&base_apr)
        .arg(&cand_apr)
        .arg(&seed)
        .output()
        .expect("promote");
    assert!(
        prom.status.success(),
        "promote failed: {}",
        String::from_utf8_lossy(&prom.stderr)
    );
    let prom_out = String::from_utf8_lossy(&prom.stdout);
    assert!(prom_out.contains("\"promoted\":true"), "stdout={prom_out}");
    assert!(prom_out.contains("\"parity_ok\":6"), "stdout={prom_out}");

    assert!(Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&seed)
        .arg("--out")
        .arg(&baked)
        .status()
        .expect("bake --dir")
        .success());
    let st = Command::new(bin)
        .args(["bake", "--stats"])
        .arg(&baked)
        .output()
        .expect("bake --stats");
    assert!(st.status.success());
    let st_out = String::from_utf8_lossy(&st.stdout);
    assert!(st_out.contains("\"bundles\":6"), "stdout={st_out}");
    assert!(st_out.contains("\"all_sub_4kib\":true"), "stdout={st_out}");

    let _ = std::fs::remove_dir_all(&root);
}
