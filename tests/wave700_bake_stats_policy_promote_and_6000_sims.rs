//! SEXAMILLENNIAL 6,000+ SIMS, OCTINGENTENNIAL 800+ YAML, BAKE --stats & POLICY --promote (v5.700.0).

use std::path::Path;
use std::process::Command;

#[test]
fn wave700_bake_stats_and_policy_promote_with_tamper_guards() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-w700-{}", std::process::id()));
    let src_dir = root.join("src");
    let out_dir = root.join("out");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&src_dir).expect("mkdir src");

    for i in 1..=50 {
        for pfx in ["yaml_oct_game", "yaml_oct_kernel"] {
            let name = format!("{pfx}_{i:03}.yaml");
            std::fs::copy(Path::new("examples/yaml").join(&name), src_dir.join(&name))
                .expect("copy");
        }
    }

    // 1. Batch bake 100 new YAML modules and verify --stats JSON telemetry
    let bk = Command::new(bin)
        .args(["bake", "--dir"])
        .arg(&src_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .expect("bake --dir");
    assert!(
        bk.status.success() && String::from_utf8_lossy(&bk.stdout).contains("baked 100 bundles"),
        "bake failed: {}",
        String::from_utf8_lossy(&bk.stderr)
    );

    let st = Command::new(bin)
        .args(["bake", "--stats"])
        .arg(&out_dir)
        .output()
        .expect("bake --stats");
    let st_out = String::from_utf8_lossy(&st.stdout);
    assert!(
        st.status.success(),
        "bake --stats failed: {}",
        String::from_utf8_lossy(&st.stderr)
    );
    assert!(st_out.contains("\"bundles\":100"), "stdout={st_out}");
    assert!(st_out.contains("\"all_sub_4kib\":true"), "stdout={st_out}");

    // 2. Policy --promote atomic gate on a subset of the new YAML modules
    let rl_seed = root.join("rl_seed");
    std::fs::create_dir_all(&rl_seed).expect("mkdir rl_seed");
    for name in ["yaml_oct_game_001.yaml", "yaml_oct_kernel_001.yaml"] {
        std::fs::copy(Path::new("examples/yaml").join(name), rl_seed.join(name)).expect("copy");
    }
    let old_apr = root.join("old.apr");
    let new_apr = root.join("new.apr");
    let t0 = Command::new(bin)
        .args(["policy", "--train"])
        .arg(&old_apr)
        .arg(rl_seed.join("yaml_oct_game_001.yaml"))
        .output()
        .expect("train old");
    assert!(t0.status.success());
    std::fs::copy(&old_apr, &new_apr).expect("copy old->new");
    let t1 = Command::new(bin)
        .args(["policy", "--train-dir"])
        .arg(&new_apr)
        .arg(&rl_seed)
        .output()
        .expect("train new");
    assert!(t1.status.success());

    let pr = Command::new(bin)
        .args(["policy", "--promote"])
        .arg(&old_apr)
        .arg(&new_apr)
        .arg(&rl_seed)
        .output()
        .expect("promote");
    let pr_out = String::from_utf8_lossy(&pr.stdout);
    assert!(
        pr.status.success(),
        "promote failed: {}",
        String::from_utf8_lossy(&pr.stderr)
    );
    assert!(pr_out.contains("\"promoted\":true"), "stdout={pr_out}");
    assert!(pr_out.contains("\"parity_ok\":2"), "stdout={pr_out}");

    // 3. 1-byte tamper rejection on --stats and --promote
    let idx = out_dir.join("INDEX.txt");
    let mut ib = std::fs::read(&idx).expect("read idx");
    ib[0] ^= 0x01;
    std::fs::write(&idx, &ib).expect("tamper idx");
    let bad_st = Command::new(bin)
        .args(["bake", "--stats"])
        .arg(&out_dir)
        .output()
        .expect("stats tampered");
    assert!(
        !bad_st.status.success(),
        "tampered INDEX.txt must fail --stats"
    );

    let mut pb = std::fs::read(&new_apr).expect("read new_apr");
    let last = pb.len() - 2;
    pb[last] ^= 0x01;
    std::fs::write(&new_apr, &pb).expect("tamper new_apr");
    let bad_pr = Command::new(bin)
        .args(["policy", "--promote"])
        .arg(&old_apr)
        .arg(&new_apr)
        .arg(&rl_seed)
        .output()
        .expect("promote tampered");
    assert!(
        !bad_pr.status.success(),
        "tampered candidate must fail --promote"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wave700_sexamillennial_6000_sims_and_800_yaml_verified() {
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
    assert!(sim_count >= 6000, "expected >= 6000 sims, got {sim_count}");
    assert!(
        yaml_count >= 800,
        "expected >= 800 yaml modules, got {yaml_count}"
    );

    let mut names: Vec<String> = (1..500)
        .map(|i| format!("sexam_sim_{i:03}.ruchy"))
        .collect();
    names.push("sexamillennial_6000_sovereign_apex.ruchy".to_string());
    for name in &names {
        let src = std::fs::read_to_string(Path::new("examples/wasm").join(name)).expect("read");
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
}
