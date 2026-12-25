//! Live Adaptive EXP3 Differential Fuzzer CLI Gate (v5.1200.0).

use std::process::Command;

#[test]
fn wave1200_policy_fuzz_cli_runs_deterministic_differential_rounds_and_rejects_bad_args() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let out = Command::new(bin)
        .args(["policy", "--fuzz", "40"])
        .output()
        .expect("policy --fuzz 40");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "policy --fuzz 40 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("\"rounds\":40"), "stdout={stdout}");
    assert!(stdout.contains("\"parity_ok\":40"), "stdout={stdout}");
    assert!(stdout.contains("\"divergences\":0"), "stdout={stdout}");

    // Determinism: running twice produces byte-identical JSON output
    let out2 = Command::new(bin)
        .args(["policy", "--fuzz", "40"])
        .output()
        .expect("policy --fuzz 40 second run");
    assert_eq!(
        out.stdout, out2.stdout,
        "policy --fuzz must be deterministic"
    );

    // Anti-vacuity / range guard: 0 rounds or > 5000 rounds refused
    let zero = Command::new(bin)
        .args(["policy", "--fuzz", "0"])
        .output()
        .expect("policy --fuzz 0");
    assert!(!zero.status.success(), "0 rounds must be refused");

    let huge = Command::new(bin)
        .args(["policy", "--fuzz", "99999"])
        .output()
        .expect("policy --fuzz 99999");
    assert!(!huge.status.success(), "99999 rounds must be refused");
}
