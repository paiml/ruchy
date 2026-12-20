//! Closed-loop RL policy --eval / --diff + SEPTCENTENNIAL 700+ Pure-YAML + 5,500+ Sims (v5.600.0).

use std::path::Path;
use std::process::Command;

#[test]
fn wave600_policy_eval_and_diff_closed_loop_with_tamper_and_empty_dir_guards() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w600-rl-{}", std::process::id()));
    let seed = root.join("seed");
    let empty = root.join("empty");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&seed).expect("mkdir seed");
    std::fs::create_dir_all(&empty).expect("mkdir empty");

    for name in [
        "yaml_sept_game_001.yaml",
        "yaml_sept_game_002.yaml",
        "yaml_sept_kernel_001.yaml",
        "yaml_sept_kernel_002.yaml",
    ] {
        std::fs::copy(Path::new("examples/yaml").join(name), seed.join(name)).expect("copy");
    }

    let base_apr = root.join("baseline.apr");
    let trained_apr = root.join("trained.apr");

    let emit = Command::new(bin)
        .args(["policy", "--emit"])
        .arg(&base_apr)
        .output()
        .expect("emit");
    assert!(emit.status.success());

    std::fs::copy(&base_apr, &trained_apr).expect("copy baseline");
    let train = Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&trained_apr)
        .arg(&seed)
        .output()
        .expect("train-dir");
    assert!(
        train.status.success(),
        "train-dir failed: {}",
        String::from_utf8_lossy(&train.stderr)
    );

    // 1. --eval succeeds with 100% Stage-A parity
    let ev = Command::new(bin)
        .args(["policy", "--eval"])
        .arg(&trained_apr)
        .arg(&seed)
        .output()
        .expect("eval");
    let ev_out = String::from_utf8_lossy(&ev.stdout);
    assert!(
        ev.status.success(),
        "eval failed: {}",
        String::from_utf8_lossy(&ev.stderr)
    );
    assert!(ev_out.contains("\"evaluated\":4"), "stdout={ev_out}");
    assert!(ev_out.contains("\"parity_ok\":4"), "stdout={ev_out}");

    // 2. Anti-vacuity: --eval refuses empty directory
    let ev_empty = Command::new(bin)
        .args(["policy", "--eval"])
        .arg(&trained_apr)
        .arg(&empty)
        .output()
        .expect("eval empty");
    assert!(!ev_empty.status.success(), "empty dir must be refused");

    // 3. --diff identity == changed:false, l2_shift:0.000000
    let diff_id = Command::new(bin)
        .args(["policy", "--diff"])
        .arg(&base_apr)
        .arg(&base_apr)
        .output()
        .expect("diff id");
    let id_out = String::from_utf8_lossy(&diff_id.stdout);
    assert!(diff_id.status.success());
    assert!(id_out.contains("\"changed\":false"), "stdout={id_out}");
    assert!(id_out.contains("\"l2_shift\":0.000000"), "stdout={id_out}");

    // 4. --diff baseline vs trained shows real weight shift and updates_delta > 0
    let diff_tr = Command::new(bin)
        .args(["policy", "--diff"])
        .arg(&base_apr)
        .arg(&trained_apr)
        .output()
        .expect("diff trained");
    let tr_out = String::from_utf8_lossy(&diff_tr.stdout);
    assert!(diff_tr.status.success());
    assert!(tr_out.contains("\"changed\":true"), "stdout={tr_out}");
    assert!(tr_out.contains("\"updates_delta\":8"), "stdout={tr_out}");

    // 5. 1-byte tamper rejection on both --eval and --diff
    let bad_apr = root.join("tampered.apr");
    let mut bytes = std::fs::read(&trained_apr).expect("read apr");
    let last = bytes.len() - 2;
    bytes[last] ^= 0x01;
    std::fs::write(&bad_apr, &bytes).expect("write tampered");
    let bad_ev = Command::new(bin)
        .args(["policy", "--eval"])
        .arg(&bad_apr)
        .arg(&seed)
        .output()
        .expect("eval tampered");
    assert!(
        !bad_ev.status.success(),
        "tampered apr must be rejected by --eval"
    );
    let bad_df = Command::new(bin)
        .args(["policy", "--diff"])
        .arg(&base_apr)
        .arg(&bad_apr)
        .output()
        .expect("diff tampered");
    assert!(
        !bad_df.status.success(),
        "tampered apr must be rejected by --diff"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave600_septcentennial_700_yaml_and_5500_sims_verified() {
    let sim_count = std::fs::read_dir("examples/wasm")
        .expect("read examples/wasm")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("ruchy"))
        .count();
    let yaml_count = std::fs::read_dir("examples/yaml")
        .expect("read examples/yaml")
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("yaml"))
        .count();
    assert!(sim_count >= 5500, "expected >= 5500 sims, got {sim_count}");
    assert!(
        yaml_count >= 700,
        "expected >= 700 yaml modules, got {yaml_count}"
    );

    // Verify all 500 new sims for VM == JIT and < 4 KiB zero-WASI Direct WASM
    for i in 1..=500 {
        let name = format!("sex_sim_{i:03}.ruchy");
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(&name)).expect("read");
        let module = ruchy::lower::lower(
            &ruchy::check::check(&ruchy::parse::parse(&src).expect("parse")).expect("check"),
        );
        let vm_out = ruchy::vm::run(&module).expect("vm").trim().to_string();
        let mut sink = Vec::new();
        let jit_out = ruchy::vm::run_with(&module, &mut sink, ruchy::vm::Engine::Jit)
            .expect("jit")
            .trim()
            .to_string();
        assert_eq!(vm_out, jit_out, "{name}: VM != JIT");
        let wasm = ruchy::wasm::emit::emit_direct(&module, &[]).expect("wasm");
        assert!(
            wasm.len() < 4096,
            "{name}: wasm size {} >= 4096",
            wasm.len()
        );
    }

    // Batch bake & verify all 100 new YAML modules
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w600-yaml-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir");
    for i in 1..=50 {
        for pfx in ["yaml_sept_game", "yaml_sept_kernel"] {
            let name = format!("{pfx}_{i:03}.yaml");
            std::fs::copy(Path::new("examples/yaml").join(&name), src_dir.join(&name))
                .expect("copy");
        }
    }
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 100 bundles"),
        "bake failed: {}",
        String::from_utf8_lossy(&bk.stderr)
    );
    let bv = Command::new(bin)
        .args(["bake", "--verify-dir"])
        .arg(&out_dir)
        .output()
        .expect("verify");
    assert!(
        bv.status.success() && String::from_utf8_lossy(&bv.stdout).contains("verified 100 bundles"),
        "verify failed: {}",
        String::from_utf8_lossy(&bv.stderr)
    );
    let _ = std::fs::remove_dir_all(&root);
}
