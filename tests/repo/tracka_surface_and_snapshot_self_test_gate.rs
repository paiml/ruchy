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

    let test_script = "scripts/binary_snapshot_test.ruchy";
    let chk_test = Command::new(bin)
        .args(["check", test_script])
        .output()
        .expect("ruchy check scripts/binary_snapshot_test.ruchy");
    assert!(
        chk_test.status.success(),
        "ruchy check {test_script} failed: stdout={} stderr={}",
        String::from_utf8_lossy(&chk_test.stdout),
        String::from_utf8_lossy(&chk_test.stderr)
    );
    let st_test = Command::new(bin)
        .args(["run", test_script, "--", "--self-test"])
        .env("RUCHY", bin)
        .output()
        .expect("ruchy run scripts/binary_snapshot_test.ruchy -- --self-test");
    let st_test_stdout = String::from_utf8_lossy(&st_test.stdout);
    assert!(
        st_test.status.success(),
        "{test_script} --self-test failed: stdout={st_test_stdout} stderr={}",
        String::from_utf8_lossy(&st_test.stderr)
    );
    assert!(
        st_test_stdout.contains("SELF-TEST OK: binary_snapshot_test.ruchy"),
        "{test_script} --self-test missing pass marker: stdout={st_test_stdout}"
    );
}
