//! The command line, through `cli::run` and through the binary itself.

use ruchy::cli::{run, FAULTED, OK, REJECTED, USAGE};
use std::path::PathBuf;
use std::process::Command;

/// A file holding `src`, in a directory of this test run.
fn file(name: &str, src: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(name);
    std::fs::write(&path, src).unwrap_or_else(|e| panic!("{e}"));
    path.to_string_lossy().into_owned()
}

/// The exit status, standard output and standard error of a command.
fn ruchy(args: &[&str]) -> (u8, String, String) {
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = run(&args, &mut out, &mut err);
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap_or_default();
    (status, text(out), text(err))
}

#[test]
fn run_prints_what_main_gives() {
    let f = file("ok.ruchy", "def main : Int := 6 * 7\n");
    assert_eq!(ruchy(&["run", &f]), (OK, "42\n".to_string(), String::new()));
}

#[test]
fn a_fault_is_reported_with_its_own_status() {
    let f = file("fault.ruchy", "def main : Int := 1 / 0\n");
    let (status, out, err) = ruchy(&["run", &f]);
    assert_eq!((status, out.as_str()), (FAULTED, ""));
    assert_eq!(err, format!("{f}: fault: division by zero\n"));
}

#[test]
fn a_compile_error_names_the_file_line_and_column() {
    let syntax = file("syntax.ruchy", "def main : Int := (\n");
    let (status, out, err) = ruchy(&["run", &syntax]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(err.starts_with(&format!("{syntax}:1:")), "{err}");

    let types = file("types.ruchy", "def main : Int :=\n  true\n");
    let (status, _, err) = ruchy(&["check", &types]);
    assert_eq!(status, REJECTED);
    assert!(err.starts_with(&format!("{types}:2:3: ")), "{err}");
}

#[test]
fn check_says_nothing_about_a_good_program() {
    let f = file("good.ruchy", "def main : Int := 1 / 0\n");
    assert_eq!(ruchy(&["check", &f]), (OK, String::new(), String::new()));
}

#[test]
fn ir_prints_the_dump() {
    let f = file("ir.ruchy", "def main : Int := 1\n");
    let (status, out, err) = ruchy(&["ir", &f]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(
        out.ends_with("fn main() -> Int\n body\n  r0: Int = const 1\n  ret r0\n"),
        "{out}"
    );
}

#[test]
fn a_file_that_cannot_be_read_is_rejected() {
    let (status, out, err) = ruchy(&["run", "/nowhere/at/all.ruchy"]);
    assert_eq!((status, out.as_str()), (REJECTED, ""));
    assert!(err.starts_with("/nowhere/at/all.ruchy: "), "{err}");
}

#[test]
fn version_and_help() {
    let version = format!("ruchy {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!(ruchy(&["--version"]), (OK, version, String::new()));
    let (status, out, err) = ruchy(&["--help"]);
    assert_eq!((status, err.as_str()), (OK, ""));
    assert!(out.starts_with("usage: ruchy <command> <file>\n"));
}

#[test]
fn a_bad_command_line_prints_the_usage() {
    for args in [
        &[][..],
        &["run"],
        &["fly", "x"],
        &["run", "a", "b"],
        &["--nope"],
    ] {
        let (status, out, err) = ruchy(args);
        assert_eq!((status, out.as_str()), (USAGE, ""), "{args:?}");
        assert!(err.starts_with("ruchy: "), "{err}");
        assert!(err.contains("usage: ruchy <command> <file>"), "{err}");
    }
    assert!(ruchy(&["fly", "x"])
        .2
        .starts_with("ruchy: unknown command `fly`\n"));
}

#[test]
fn a_closed_stream_does_not_change_the_status() {
    struct Closed;
    impl std::io::Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert!(std::io::Write::flush(&mut Closed).is_ok());
    assert_eq!(
        run(&["--version".to_string()], &mut Closed, &mut Closed),
        OK
    );
    assert_eq!(run(&[], &mut Closed, &mut Closed), USAGE);
}

#[test]
fn the_binary_is_the_same_command() {
    let f = file("bin.ruchy", "def main : Int := 6 * 7\n");
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .args(args)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        (
            o.status.code(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    };
    assert_eq!(run(&["run", &f]), (Some(0), "42\n".to_string()));
    assert_eq!(run(&[]), (Some(2), String::new()));
}
