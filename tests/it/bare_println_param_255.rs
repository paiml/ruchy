//! ruchy#255 item 5 (remainder, ruchy#343 body): a parameter used only as a bare
//! `println(who)` argument is emitted as `i32` on main when there is no call
//! site. The f-string form is fixed by #343; the bare form must be `String` too.

use assert_cmd::Command;
use std::process::Command as StdCommand;

const GREET_BARE: &str = "fun greet(who) {\n    println(who);\n}\n\ngreet(\"Ruchy\");\n";
const GREET_BARE_NO_CALL: &str = "fun greet(who) {\n    println(who);\n}\n";

fn transpile(source: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = dir.path().join("greet.ruchy");
    std::fs::write(&src, source).expect("write source");
    let out = Command::cargo_bin("ruchy")
        .expect("ruchy binary is built")
        .arg("transpile")
        .arg(&src)
        .output()
        .expect("ruchy runs");
    assert!(
        out.status.success(),
        "transpile failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (dir, String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn test_ruchy_255_item5_bare_println_param_emits_string() {
    let (_dir, rust) = transpile(GREET_BARE);
    assert!(
        rust.contains("fn greet(who: String)"),
        "expected `who: String` for a bare println parameter called with a literal, got:\n{rust}"
    );
}

#[test]
fn test_ruchy_255_item5_bare_println_param_no_call_site_is_string() {
    let (_dir, rust) = transpile(GREET_BARE_NO_CALL);
    assert!(
        rust.contains("fn greet(who: String)"),
        "expected `who: String` for a bare println parameter with no call site, got:\n{rust}"
    );
}

#[test]
fn test_ruchy_255_item5_bare_println_param_program_builds_and_prints() {
    let (dir, rust) = transpile(GREET_BARE);
    let rs = dir.path().join("greet.rs");
    let bin = dir.path().join("greet_bin");
    std::fs::write(&rs, &rust).expect("write rust");
    let build = StdCommand::new("rustc")
        .args(["--edition=2021", "--crate-type=bin", "-o"])
        .arg(&bin)
        .arg(&rs)
        .output()
        .expect("rustc runs");
    assert!(
        build.status.success(),
        "generated program does not build:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = StdCommand::new(&bin).output().expect("binary runs");
    assert!(
        run.status.success(),
        "generated binary failed: {:?}",
        run.status
    );
    // ruchy#347: a single-identifier println still prints a String with {:?},
    // so the output is quoted. Assert the value is printed until #347 lands.
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(stdout.contains("Ruchy"), "binary printed: {stdout:?}");
}
