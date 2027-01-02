//! Release and double-build scripts syntax and self-test gate.

use std::process::Command;

#[test]
fn tracka_release_scripts_pass_syntax_and_self_test() {
    let script = "scripts/check-double-build.sh";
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

    let bin = env!("CARGO_BIN_EXE_ruchy");
    let rscript = "scripts/release-check.ruchy";
    let chk = Command::new(bin)
        .args(["check", rscript])
        .output()
        .expect("ruchy check");
    assert!(
        chk.status.success(),
        "ruchy check {rscript} failed: stdout={} stderr={}",
        String::from_utf8_lossy(&chk.stdout),
        String::from_utf8_lossy(&chk.stderr)
    );
    let st = Command::new(bin)
        .args(["run", rscript, "--", "--self-test"])
        .output()
        .expect("ruchy run --self-test");
    let stdout = String::from_utf8_lossy(&st.stdout);
    assert!(
        st.status.success(),
        "ruchy run {rscript} -- --self-test failed: stdout={stdout} stderr={}",
        String::from_utf8_lossy(&st.stderr)
    );
    assert!(
        stdout.contains("self-test passed"),
        "{rscript} --self-test missing pass marker: stdout={stdout}"
    );

    for bad_args in [
        &["run", rscript][..],
        &["run", rscript, "--", ""][..],
        &["run", rscript, "--", "v1.0.0", "extra"][..],
    ] {
        let bad = Command::new(bin)
            .args(bad_args)
            .output()
            .expect("ruchy run bad args");
        assert!(
            !bad.status.success(),
            "ruchy {:?} unexpectedly succeeded",
            bad_args
        );
        assert!(
            String::from_utf8_lossy(&bad.stderr).contains("usage:"),
            "ruchy {:?} missing usage on stderr: {}",
            bad_args,
            String::from_utf8_lossy(&bad.stderr)
        );
    }
}
