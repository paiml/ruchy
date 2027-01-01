//! Operations scripts syntax, self-test, and unit-test gate.

use std::process::Command;

#[test]
fn tracka_ops_scripts_pass_syntax_and_self_test() {
    for (script, marker) in [
        (
            "scripts/file-ticket.sh",
            "SELF-TEST OK: file-ticket.sh self-test passed",
        ),
        (
            "scripts/measure-caps.sh",
            "SELF-TEST OK: measure-caps.sh self-test passed",
        ),
        (
            "scripts/rustc-cache.sh",
            "SELF-TEST OK: rustc-cache.sh self-test passed",
        ),
        (
            "scripts/check-emitted.sh",
            "SELF-TEST OK: check-emitted.sh self-test passed",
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

    let ft = Command::new("bash")
        .arg("scripts/tests/file-ticket_test.sh")
        .output()
        .expect("file-ticket_test.sh");
    assert!(
        ft.status.success(),
        "scripts/tests/file-ticket_test.sh failed: stdout={} stderr={}",
        String::from_utf8_lossy(&ft.stdout),
        String::from_utf8_lossy(&ft.stderr)
    );
}
