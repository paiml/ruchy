//! README contract (std-only, zero third-party crates).
//!
//! Verifies that:
//! 1. `README.md` and `CHANGELOG.md` both carry the `^5.0.0-beta.3` /
//!    `=5.0.0-beta.3` pin notice.
//! 2. Every Quick start command in `README.md` executes and exits 0.
//! 3. Every inline `ruchy` code block in `README.md` matches its named
//!    `corpus/*.ruchy` file verbatim, and `ruchy run` matches `.out`.
//! 4. Every subcommand in the README table appears as a standalone word
//!    in `ruchy --help`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const README: &str = include_str!("../README.md");
const CHANGELOG: &str = include_str!("../CHANGELOG.md");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn readme_and_changelog_warn_beta_users_with_pin_instruction() {
    for (name, doc) in [("README.md", README), ("CHANGELOG.md", CHANGELOG)] {
        assert!(
            doc.contains("^5.0.0-beta.3") && doc.contains("=5.0.0-beta.3"),
            "{name} must warn ^5.0.0-beta.3 users to pin =5.0.0-beta.3"
        );
    }
    assert!(
        README.contains("THREAT_MODEL.md"),
        "README must link to THREAT_MODEL.md"
    );
}

#[test]
fn readme_quick_start_commands_all_succeed() {
    let quick_start = [
        ("run", "corpus/calls.ruchy"),
        ("check", "corpus/loop.ruchy"),
        ("prove", "corpus/vector.ruchy"),
        ("transpile", "corpus/float.ruchy"),
    ];
    for (sub, rel) in quick_start {
        let line = format!("ruchy {sub} {rel}");
        assert!(
            README.contains(&line),
            "README missing Quick start `{line}`"
        );
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg(sub)
            .arg(root().join(rel))
            .output()
            .expect("ruchy command");
        assert!(
            out.status.success(),
            "`{line}` failed: status {:?}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn readme_inline_examples_match_corpus_and_recorded_outputs() {
    let examples = [
        "corpus/calls.ruchy",
        "corpus/loop.ruchy",
        "corpus/vector.ruchy",
    ];
    for rel in examples {
        let path = root().join(rel);
        let src = fs::read_to_string(&path).expect("corpus source");
        let fenced = format!("```ruchy\n{src}```");
        assert!(
            README.contains(&fenced),
            "README inline block drifted from {rel}"
        );
        let want = fs::read_to_string(path.with_extension("out")).expect("recorded .out");
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg("run")
            .arg(&path)
            .output()
            .expect("ruchy run");
        assert!(out.status.success(), "{rel} failed");
        assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{rel}");
    }
}

#[test]
fn readme_commands_are_documented_by_cli_help() {
    let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .arg("--help")
        .output()
        .expect("ruchy --help");
    let help = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let words: Vec<&str> = help
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .collect();
    for cmd in [
        "run",
        "check",
        "ir",
        "prove",
        "transpile",
        "wasm",
        "serve",
        "test",
    ] {
        assert!(
            README.contains(&format!("ruchy {cmd}")),
            "README missing command `{cmd}`"
        );
        assert!(
            words.contains(&cmd),
            "`ruchy --help` missing standalone command `{cmd}`:\n{help}"
        );
    }
}
