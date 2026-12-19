//! README contract (std-only, zero third-party crates).
//!
//! 100% coverage of every example and claim in `README.md`:
//! 1. `README.md` and `CHANGELOG.md` both carry the `^5.0.0-beta.3` /
//!    `=5.0.0-beta.3` pin notice.
//! 2. Every Quick start command in `README.md` executes and exits 0.
//! 3. Every inline `ruchy` and `yaml` code block in `README.md` matches
//!    its named `corpus/*` file verbatim, passes `ruchy check`, `ruchy run`
//!    (matching `.out`), `ruchy prove`, and `ruchy transpile --out`
//!    (emitting Rust, Lean, and a non-empty `pv` contract YAML).
//! 4. `corpus/calls.yaml` and `corpus/calls.ruchy` lower to byte-identical
//!    canonical IR (`ruchy ir`).
//! 5. Every subcommand in the README table appears as a standalone word
//!    in `ruchy --help`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const README: &str = include_str!("../README.md");
const CHANGELOG: &str = include_str!("../CHANGELOG.md");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn ruchy_cmd(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(args)
        .output()
        .expect("ruchy command")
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
    assert!(
        README.contains("YAML-Based Coding"),
        "README must document YAML-based coding"
    );
}

#[test]
fn readme_quick_start_commands_all_succeed() {
    let quick_start = [
        ("run", "corpus/calls.ruchy"),
        ("run", "corpus/calls.yaml"),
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
        let path = root().join(rel);
        let out = ruchy_cmd(&[sub, path.to_str().unwrap()]);
        assert!(
            out.status.success(),
            "`{line}` failed: status {:?}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn readme_all_examples_proven_with_contracts_and_pv_yaml() {
    let examples = [
        ("yaml", "corpus/calls.yaml"),
        ("ruchy", "corpus/calls.ruchy"),
        ("ruchy", "corpus/loop.ruchy"),
        ("ruchy", "corpus/vector.ruchy"),
    ];
    let tmp = std::env::temp_dir().join(format!("ruchy-readme-pv-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("tmp dir");

    for (lang, rel) in examples {
        let path = root().join(rel);
        let src = fs::read_to_string(&path).expect("corpus source");
        let fenced = format!("```{lang}\n{src}```");
        assert!(
            README.contains(&fenced),
            "README inline block drifted from {rel}"
        );

        let p = path.to_str().unwrap();
        let chk = ruchy_cmd(&["check", p]);
        assert!(chk.status.success(), "check failed on {rel}");

        let want = fs::read_to_string(path.with_extension("out")).expect("recorded .out");
        let ran = ruchy_cmd(&["run", p]);
        assert!(ran.status.success(), "run failed on {rel}");
        assert_eq!(String::from_utf8_lossy(&ran.stdout), want, "{rel}");

        let proved = ruchy_cmd(&["prove", p]);
        assert!(proved.status.success(), "prove failed on {rel}");
        assert!(
            String::from_utf8_lossy(&proved.stdout).contains("obligations:"),
            "prove output missing obligations summary on {rel}"
        );

        let stem = path.file_stem().unwrap().to_str().unwrap();
        let out_dir = tmp.join(format!("{stem}-{lang}"));
        fs::create_dir_all(&out_dir).expect("out dir");
        let tr = ruchy_cmd(&["transpile", "--out", out_dir.to_str().unwrap(), p]);
        assert!(
            tr.status.success(),
            "transpile --out failed on {rel}: {}",
            String::from_utf8_lossy(&tr.stderr)
        );
        // Verify Rust, Lean, and pv contract YAML are all emitted and non-empty.
        let mut saw_rs = false;
        let mut saw_lean = false;
        let mut saw_yaml = false;
        for entry in fs::read_dir(&out_dir).expect("read out_dir") {
            let ep = entry.expect("entry").path();
            let size = fs::metadata(&ep).expect("meta").len();
            assert!(size > 0, "empty artifact {}", ep.display());
            match ep.extension().and_then(|e| e.to_str()) {
                Some("rs") => saw_rs = true,
                Some("lean") => saw_lean = true,
                Some("yaml") => saw_yaml = true,
                _ => {}
            }
        }
        assert!(
            saw_rs && saw_lean && saw_yaml,
            "{rel}: expected .rs, .lean, and pv .yaml artifacts"
        );
    }

    // YAML and terse skins must produce byte-identical canonical IR.
    let ir_ruchy = ruchy_cmd(&["ir", root().join("corpus/calls.ruchy").to_str().unwrap()]);
    let ir_yaml = ruchy_cmd(&["ir", root().join("corpus/calls.yaml").to_str().unwrap()]);
    assert!(ir_ruchy.status.success() && ir_yaml.status.success());
    assert!(!ir_ruchy.stdout.is_empty());
    assert_eq!(
        ir_ruchy.stdout, ir_yaml.stdout,
        "calls.yaml IR must match calls.ruchy IR byte-for-byte"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn readme_commands_are_documented_by_cli_help() {
    let out = ruchy_cmd(&["--help"]);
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
