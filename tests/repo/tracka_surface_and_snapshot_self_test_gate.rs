//! Surface extractor and binary snapshot freshness scripts syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_surface_and_snapshot_scripts_pass_syntax_and_self_test() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let (script, marker) = (
        "prelude/surface.ruchy",
        "SELF-TEST OK: surface.ruchy self-test passed",
    );
    let chk = Command::new(bin)
        .args(["check", script])
        .output()
        .expect("ruchy check");
    assert!(
        chk.status.success(),
        "ruchy check {script} failed: stdout={} stderr={}",
        String::from_utf8_lossy(&chk.stdout),
        String::from_utf8_lossy(&chk.stderr)
    );
    let st = Command::new(bin)
        .args(["run", script, "--", "--self-test"])
        .env("RUCHY", bin)
        .output()
        .expect("script --self-test");
    let stdout = String::from_utf8_lossy(&st.stdout);
    assert!(
        st.status.success(),
        "{script} --self-test failed: stdout={stdout} stderr={}",
        String::from_utf8_lossy(&st.stderr)
    );
    assert!(
        stdout.contains(marker),
        "{script} --self-test missing pass marker {marker:?}: stdout={stdout}"
    );

    let syn_test = Command::new("bash")
        .args(["-n", "scripts/binary_snapshot_test.sh"])
        .output()
        .expect("bash -n scripts/binary_snapshot_test.sh");
    assert!(
        syn_test.status.success(),
        "bash -n scripts/binary_snapshot_test.sh failed: {}",
        String::from_utf8_lossy(&syn_test.stderr)
    );
}
