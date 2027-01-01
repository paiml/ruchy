//! Metrics and ruchy-book validation scripts syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_metrics_and_book_scripts_pass_syntax_and_self_test() {
    for (script, marker) in [
        (
            "scripts/measure-ci-time.sh",
            "SELF-TEST OK: measure-ci-time.sh self-test passed",
        ),
        (
            "scripts/record-metric.sh",
            "SELF-TEST OK: record-metric.sh self-test passed",
        ),
        (
            "scripts/validate-ruchy-book.sh",
            "SELF-TEST OK: validate-ruchy-book.sh self-test passed",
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
}
