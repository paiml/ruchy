//! ruchy#347: a bare `println(x)` of a String parameter was emitted with
//! `{:?}`, so the program printed `"Ruchy"` with quotes. A String value must
//! print with `{}`.

use std::process::Command as StdCommand;

const GREET: &str = "fun greet(who: String) {\n    println(who);\n}\n\ngreet(\"Ruchy\");\n";

fn build_and_run(source: &str) -> String {
    let dir = tempfile::tempdir().expect("tempdir");
    let src = dir.path().join("greet.ruchy");
    std::fs::write(&src, source).expect("write source");
    let out = assert_cmd::Command::cargo_bin("ruchy")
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
    let rust = String::from_utf8_lossy(&out.stdout).into_owned();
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
        "generated program does not build:\n{}\n{rust}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = StdCommand::new(&bin).output().expect("binary runs");
    String::from_utf8_lossy(&run.stdout).into_owned()
}

#[test]
fn test_DEPYLER_347_println_string_param_prints_unquoted() {
    assert_eq!(build_and_run(GREET), "Ruchy\n");
}
