//! MILLENNIAL 1,000+ PURE-YAML MODULES & SEPTEMMILLENNIAL 7,000+ SIMS + COMPLETE CLI HELP (v5.800.0).

use std::process::Command;

#[test]
fn wave800_cli_help_documents_all_bake_policy_and_run_flags() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let run_h = Command::new(bin)
        .args(["run", "--help"])
        .output()
        .expect("run help");
    assert!(run_h.status.success());
    assert!(String::from_utf8_lossy(&run_h.stdout).contains("--policy"));

    let bake_h = Command::new(bin)
        .args(["bake", "--help"])
        .output()
        .expect("bake help");
    assert!(bake_h.status.success());
    let bh = String::from_utf8_lossy(&bake_h.stdout);
    for flag in ["--dir", "--verify-dir", "--stats"] {
        assert!(bh.contains(flag), "bake --help missing {flag}: {bh}");
    }

    let pol_h = Command::new(bin)
        .args(["policy", "--help"])
        .output()
        .expect("policy help");
    assert!(pol_h.status.success());
    let ph = String::from_utf8_lossy(&pol_h.stdout);
    for flag in [
        "--self-test",
        "--emit",
        "--verify",
        "--inspect",
        "--observe",
        "--select",
        "--train",
        "--train-dir",
        "--eval",
        "--diff",
        "--promote",
    ] {
        assert!(ph.contains(flag), "policy --help missing {flag}: {ph}");
    }
}
