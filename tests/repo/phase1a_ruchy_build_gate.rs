//! Phase 1A: `ruchy build` native compiler driver gate (Fable52 <= 300 LOC cap, --size, --asm, --prove).

use std::process::Command;

#[test]
fn phase1a_build_driver_stays_under_300_loc() {
    let lines = std::fs::read_to_string("src/build.rs")
        .expect("read src/build.rs")
        .lines()
        .count();
    assert!(
        lines <= 300,
        "src/build.rs has {lines} LOC (Fable52 cap <= 300)"
    );
}

#[test]
fn phase1a_ruchy_build_std_yaml_size_asm_and_prove_guard() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-p1a-build-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    // 1. --help works
    let h = Command::new(bin)
        .args(["build", "--help"])
        .output()
        .expect("build --help");
    assert!(h.status.success());
    assert!(String::from_utf8_lossy(&h.stdout).contains("--prove"));

    // 2. Build .ruchy default vs --size + --asm, verify bit-exact parity with `ruchy run`
    let src = "corpus/loop.ruchy";
    let expected = Command::new(bin)
        .args(["run", src])
        .output()
        .expect("ruchy run");
    assert!(expected.status.success());

    let out_fast = root.join("loop_fast");
    let b_fast = Command::new(bin)
        .args(["build", "-o"])
        .arg(&out_fast)
        .arg("--asm")
        .arg(src)
        .output()
        .expect("ruchy build fast");
    let b_fast_out = String::from_utf8_lossy(&b_fast.stdout);
    assert!(
        b_fast.status.success(),
        "build fast failed: {}",
        String::from_utf8_lossy(&b_fast.stderr)
    );
    assert!(
        b_fast_out.contains("panic_bounds_checks="),
        "stdout={b_fast_out}"
    );
    assert!(
        root.join("loop_fast.s").exists(),
        "expected .s assembly file"
    );

    let run_fast = Command::new(&out_fast).output().expect("run built binary");
    assert!(run_fast.status.success());
    assert_eq!(
        run_fast.stdout, expected.stdout,
        "built binary != ruchy run"
    );

    let out_size = root.join("loop_size");
    let b_size = Command::new(bin)
        .args(["build", "--size", "-o"])
        .arg(&out_size)
        .arg(src)
        .output()
        .expect("ruchy build --size");
    assert!(b_size.status.success());
    let fast_bytes = std::fs::metadata(&out_fast).expect("stat fast").len();
    let size_bytes = std::fs::metadata(&out_size).expect("stat size").len();
    assert!(
        size_bytes < fast_bytes,
        "--size ({size_bytes} B) should be smaller than default ({fast_bytes} B)"
    );

    // 3. Build pure-YAML ML kernel and verify 0-ULP bit-exact parity with `ruchy run`
    let yaml_src = "examples/yaml/millennial_1000_yaml_sovereign_apex.yaml";
    let yaml_exp = Command::new(bin)
        .args(["run", yaml_src])
        .output()
        .expect("run yaml");
    assert!(yaml_exp.status.success());
    let out_yaml = root.join("yaml_apex");
    let b_yaml = Command::new(bin)
        .args(["build", "--size", "-o"])
        .arg(&out_yaml)
        .arg(yaml_src)
        .output()
        .expect("build yaml");
    assert!(
        b_yaml.status.success(),
        "build yaml failed: {}",
        String::from_utf8_lossy(&b_yaml.stderr)
    );
    let run_yaml = Command::new(&out_yaml).output().expect("run yaml bin");
    assert!(run_yaml.status.success());
    assert_eq!(
        run_yaml.stdout, yaml_exp.stdout,
        "YAML built binary != ruchy run"
    );

    // 4. --prove without RUCHY_LEAN must fail loudly (no silent skip!)
    let bad_prove = Command::new(bin)
        .args(["build", "--prove", "-o"])
        .arg(root.join("no_lean"))
        .arg("corpus/vector.ruchy")
        .env_remove("RUCHY_LEAN")
        .output()
        .expect("build --prove without lean");
    assert!(
        !bad_prove.status.success(),
        "--prove without RUCHY_LEAN must fail"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
#[ignore = "needs RUCHY_LEAN to name the binary of the pinned Lean"]
fn phase1a_ruchy_build_prove_with_live_lean_discharges_and_runs() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let root = std::env::temp_dir().join(format!("ruchy-p1a-lean-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let out_bin = root.join("vector_proved");
    let b = Command::new(bin)
        .args(["build", "--prove", "--asm", "-o"])
        .arg(&out_bin)
        .arg("corpus/vector.ruchy")
        .output()
        .expect("build --prove");
    let stdout = String::from_utf8_lossy(&b.stdout);
    assert!(
        b.status.success(),
        "build --prove failed: {}",
        String::from_utf8_lossy(&b.stderr)
    );
    assert!(stdout.contains("proved="), "stdout={stdout}");
    let run_built = Command::new(&out_bin).output().expect("run proved bin");
    let run_vm = Command::new(bin)
        .args(["run", "corpus/vector.ruchy"])
        .output()
        .expect("run vm");
    assert_eq!(run_built.stdout, run_vm.stdout);
    let _ = std::fs::remove_dir_all(&root);
}
