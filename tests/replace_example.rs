//! `examples/replace`: a crate that is not Ruchy, with functions from
//! `ruchy replace`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/replace")
}

/// What the command printed, if it ended well.
fn output(command: &mut Command) -> String {
    let done = command.output().expect("run");
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (out, err) = (text(&done.stdout), text(&done.stderr));
    assert!(done.status.success(), "{command:?}\n{out}\n{err}");
    out
}

fn cargo(args: &[&str]) -> String {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("replace-example");
    output(
        Command::new(env!("CARGO"))
            .args(args)
            .args(["--locked", "--offline"])
            .current_dir(example())
            .env("CARGO_TARGET_DIR", target),
    )
}

#[test]
fn the_example_is_what_its_definitions_give() {
    let file = example().join("src/level.rs");
    let mut check = Command::new(env!("CARGO_BIN_EXE_ruchy"));
    let out = output(check.args(["replace", "--check"]).arg(file));
    assert!(out.contains("2 from `ruchy replace`"), "{out}");
}

#[test]
fn the_example_builds_alone_and_is_timed() {
    // Its lock file names one package: the crate itself.
    let lock = std::fs::read_to_string(example().join("Cargo.lock")).expect("read");
    assert_eq!(lock.matches("[[package]]").count(), 1, "{lock}");
    let tests = cargo(&["test"]);
    assert!(tests.contains("3 passed"), "{tests}");
    // How fast it is depends on what else the host does, so that is printed
    // and not checked.
    let times = cargo(&["run", "--release"]);
    println!("{times}");
    for name in ["peak", "energy"] {
        let rows = times.lines().filter(|l| l.starts_with(name));
        assert_eq!(rows.count(), 3, "{times}");
    }
}
