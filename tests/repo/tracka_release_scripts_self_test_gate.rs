//! Release and double-build scripts syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_release_scripts_pass_syntax_and_self_test() {
    for script in ["scripts/check-double-build.sh", "scripts/release-check.sh"] {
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
            stdout.contains("self-test passed"),
            "{script} --self-test missing pass marker: stdout={stdout}"
        );
    }
}
