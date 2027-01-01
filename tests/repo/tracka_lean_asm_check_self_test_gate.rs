//! Lean assembly proof check script syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_lean_asm_check_scripts_pass_syntax_and_self_test() {
    for (script, marker) in [
        (
            "lean/asm/arm64/check.sh",
            "SELF-TEST OK: lean/asm/arm64/check.sh self-test passed",
        ),
        (
            "lean/asm/x86_64/check.sh",
            "SELF-TEST OK: lean/asm/x86_64/check.sh self-test passed",
        ),
    ] {
        let syn = Command::new("bash")
            .args(["-n", script])
            .output()
            .expect("syntax check");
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
