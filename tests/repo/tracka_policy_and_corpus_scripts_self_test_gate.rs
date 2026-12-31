//! Release-policy, examples, and book-corpus scripts syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_policy_and_corpus_scripts_pass_syntax_and_self_test() {
    for (script, marker) in [
        ("scripts/release-policy.sh", "PASS self-test"),
        (
            "scripts/examples.sh",
            "SELF-TEST OK: examples.sh self-test passed",
        ),
        (
            "scripts/book-corpus.sh",
            "SELF-TEST OK: book-corpus.sh self-test passed",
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
