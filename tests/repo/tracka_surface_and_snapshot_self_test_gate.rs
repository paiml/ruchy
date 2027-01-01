//! Surface extractor and binary snapshot freshness scripts syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_surface_and_snapshot_scripts_pass_syntax_and_self_test() {
    for (script, marker) in [
        (
            "prelude/surface.sh",
            "SELF-TEST OK: surface.sh self-test passed",
        ),
        (
            "scripts/binary_snapshot_fresh.sh",
            "SELF-TEST OK: binary_snapshot_fresh.sh self-test passed",
        ),
    ] {
        let syn = Command::new("bash")
            .args(["-n", script])
            .output()
            .expect("bash -n");
        assert!(
            syn.status.success(),
            "bash -n {script} failed: {}",
            String::from_utf8_lossy(&syn.stderr)
        );
        let st = Command::new("bash")
            .args([script, "--self-test"])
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
    }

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
