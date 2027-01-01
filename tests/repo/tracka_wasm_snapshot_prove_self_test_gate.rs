//! WASM build, binary snapshot, and prove script syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_wasm_snapshot_prove_scripts_pass_syntax_and_self_test() {
    for (shell, script, marker) in [
        (
            "bash",
            "scripts/binary_snapshot.sh",
            "SELF-TEST OK: binary_snapshot.sh self-test passed",
        ),
        (
            "sh",
            "wasm/build.sh",
            "SELF-TEST OK: wasm/build.sh self-test passed",
        ),
        (
            "bash",
            "examples/prove/prove-ruchy-5.sh",
            "SELF-TEST OK: prove-ruchy-5.sh self-test passed",
        ),
    ] {
        let syn = Command::new(shell)
            .args(["-n", script])
            .output()
            .expect("syntax check");
        assert!(
            syn.status.success(),
            "{shell} -n {script} failed: {}",
            String::from_utf8_lossy(&syn.stderr)
        );
        let st = Command::new(shell)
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
