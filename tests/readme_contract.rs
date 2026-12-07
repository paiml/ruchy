//! README contract, binary half (PMAT-254, `contracts/ruchy-readme-v1.yaml`).
//!
//! `src/readme_contract.rs` extracts README.md into
//! `contracts/ruchy-readme-claims.json` and proves that file fresh. This target
//! reads the claims and runs them against the `ruchy` binary cargo built from
//! the same commit: every example prints its `.expected` output, every Quick
//! start command exits 0, and every Commands-table entry is a real subcommand.

use assert_cmd::Command;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn claims() -> Value {
    let text = std::fs::read_to_string(root().join("contracts/ruchy-readme-claims.json"))
        .expect("contracts/ruchy-readme-claims.json exists");
    serde_json::from_str(&text).expect("claims file is JSON")
}

fn list(key: &str) -> Vec<String> {
    claims()[key]
        .as_array()
        .unwrap_or_else(|| panic!("claims.{key} is a list"))
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

fn ruchy(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ruchy").expect("ruchy binary is built");
    cmd.current_dir(dir)
        .timeout(std::time::Duration::from_secs(120));
    cmd
}

/// Split a README command line into argv; double quotes group words.
fn argv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, part) in line.split('"').enumerate() {
        if i % 2 == 1 {
            out.push(part.to_string());
        } else {
            out.extend(part.split_whitespace().map(String::from));
        }
    }
    out
}

#[test]
fn test_pmat_254_examples_stdout_matches_expected() {
    let examples = list("examples");
    assert!(
        !examples.is_empty(),
        "FALSIFY-RUCHY-README-007: no examples claimed (vacuous)"
    );
    for path in examples {
        let expected = std::fs::read_to_string(root().join(path.replace(".ruchy", ".expected")))
            .unwrap_or_else(|e| panic!("{path}: .expected: {e}"));
        let out = ruchy(&root()).arg(&path).output().expect("spawn ruchy");
        assert!(
            out.status.success(),
            "FALSIFY-RUCHY-README-007: `ruchy {path}` failed: {out:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            expected,
            "FALSIFY-RUCHY-README-007: {path} stdout"
        );
    }
}

/// After `ruchy compile <src> -o <bin>`, the binary must print `<src>`'s expected output.
fn check_compiled(dir: &Path, args: &[String]) {
    let (Some(src), Some(bin)) = (args.get(1), args.iter().skip_while(|a| *a != "-o").nth(1))
    else {
        panic!("FALSIFY-RUCHY-README-008: compile line needs <src> -o <bin>: {args:?}");
    };
    let expected = std::fs::read_to_string(root().join(src.replace(".ruchy", ".expected")))
        .expect(".expected");
    let out = std::process::Command::new(dir.join(bin))
        .output()
        .expect("run compiled binary");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        expected,
        "FALSIFY-RUCHY-README-008: compiled {src}"
    );
}

#[test]
fn test_pmat_254_quick_start_and_commands_run() {
    let dir = tempfile::tempdir().expect("tempdir");
    let dst = dir.path().join("examples/readme");
    std::fs::create_dir_all(&dst).expect("mkdir");
    for e in std::fs::read_dir(root().join("examples/readme")).expect("examples/readme") {
        let e = e.expect("entry");
        std::fs::copy(e.path(), dst.join(e.file_name())).expect("copy example");
    }
    for line in list("shell_commands") {
        let args: Vec<String> = argv(&line).into_iter().skip(1).collect();
        let out = ruchy(dir.path()).args(&args).output().expect("spawn ruchy");
        assert!(
            out.status.success(),
            "FALSIFY-RUCHY-README-008: `{line}` failed: {out:?}"
        );
        if args.first().map(String::as_str) == Some("compile") {
            check_compiled(dir.path(), &args);
        }
    }
    let help = ruchy(dir.path())
        .arg("--help")
        .output()
        .expect("ruchy --help");
    let help = String::from_utf8_lossy(&help.stdout).to_string();
    for cmd in list("commands") {
        let listed = help
            .lines()
            .any(|l| l.split_whitespace().next() == Some(cmd.as_str()));
        assert!(
            listed,
            "FALSIFY-RUCHY-README-008: `ruchy {cmd}` is not in `ruchy --help`"
        );
        ruchy(dir.path())
            .args([cmd.as_str(), "--help"])
            .assert()
            .success();
    }
}

#[test]
fn test_pmat_254_bare_ruchy_starts_repl() {
    let readme = std::fs::read_to_string(root().join("README.md")).expect("README.md");
    assert!(
        readme.contains("Running `ruchy` with no arguments starts the REPL."),
        "README REPL sentence moved"
    );
    let out = ruchy(&root())
        .write_stdin("1 + 1\n")
        .output()
        .expect("spawn ruchy");
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .any(|l| l.trim() == "2"),
        "REPL did not evaluate 1 + 1: {out:?}"
    );
}

#[cfg(unix)]
#[test]
fn test_make_contracts_enforces_pv_identity_version_dir_and_lint_exit() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let orig_path = std::env::var("PATH").unwrap_or_default();
    let find_tool = |name: &str| {
        std::env::split_paths(&orig_path)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
            .unwrap_or_else(|| panic!("`{name}` must be available in PATH"))
    };
    let make_bin = find_tool("make");

    let tmp = tempfile::tempdir().expect("tempdir");
    let tool_dir = tmp.path().join("sys-tools");
    std::fs::create_dir(&tool_dir).unwrap();
    for tool in ["sh", "bash", "awk", "test", "echo"] {
        symlink(find_tool(tool), tool_dir.join(tool)).unwrap();
    }
    let sys_path = tool_dir.to_string_lossy().into_owned();

    let makefile = root().join("Makefile");
    let write_stub = |dir: &Path, body: &str| {
        std::fs::create_dir(dir).unwrap();
        let pv = dir.join("pv");
        std::fs::write(&pv, body).unwrap();
        std::fs::set_permissions(&pv, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let run_make = |path_env: &str| {
        std::process::Command::new(&make_bin)
            .arg("-f")
            .arg(&makefile)
            .arg("contracts")
            .current_dir(tmp.path())
            .env("PATH", path_env)
            .output()
            .expect("spawn make")
    };

    // 1. Missing pv -> fails with explicit install error
    let missing_out = run_make(&sys_path);
    assert!(!missing_out.status.success(), "missing pv");
    assert!(
        String::from_utf8_lossy(&missing_out.stderr).contains("pv not installed"),
        "stderr: {}",
        String::from_utf8_lossy(&missing_out.stderr)
    );

    // 2. Valid pv 0.76.0 (minimal clap banner) but missing contracts/ dir -> fails dir guard
    let ok_dir = tmp.path().join("bin-ok");
    write_stub(
        &ok_dir,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'pv 0.76.0'; exit 0; fi\nif [ \"$1\" = lint ] && [ \"$2\" = --help ]; then echo 'Usage: pv lint [OPTIONS] [CONTRACT_DIR]'; exit 0; fi\nexit 0\n",
    );
    let no_dir = run_make(&format!("{}:{sys_path}", ok_dir.display()));
    assert!(!no_dir.status.success(), "missing contracts/ rejected");
    assert!(
        String::from_utf8_lossy(&no_dir.stderr).contains("contracts/ directory not found"),
        "stderr: {}",
        String::from_utf8_lossy(&no_dir.stderr)
    );

    // Create contracts/ BEFORE identity, version, lint-fail, and success tests
    std::fs::create_dir(tmp.path().join("contracts")).unwrap();

    // 3. Pipe Viewer pv(1) stub (exits 0 on `pv lint --help` with Pipe Viewer usage) -> rejected by identity guard
    let pipe_dir = tmp.path().join("bin-pipe");
    write_stub(
        &pipe_dir,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'pv 1.6.6 - Andrew Wood'; exit 0; fi\nif [ \"$1\" = lint ] && [ \"$2\" = --help ]; then echo 'Usage: pv [OPTION]... [FILE]...'; exit 0; fi\nexit 0\n",
    );
    let pipe_out = run_make(&format!("{}:{sys_path}", pipe_dir.display()));
    assert!(!pipe_out.status.success(), "pipe viewer pv(1) rejected");
    assert!(
        String::from_utf8_lossy(&pipe_out.stderr).contains("provable-contracts-cli >= 0.76"),
        "stderr: {}",
        String::from_utf8_lossy(&pipe_out.stderr)
    );

    // 4. Old provable-contracts pv 0.75.0 -> rejected by version guard
    let old_dir = tmp.path().join("bin-old");
    write_stub(
        &old_dir,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'pv 0.75.0'; exit 0; fi\nif [ \"$1\" = lint ] && [ \"$2\" = --help ]; then echo 'Usage: pv lint [OPTIONS] [CONTRACT_DIR]'; exit 0; fi\nexit 0\n",
    );
    let old_out = run_make(&format!("{}:{sys_path}", old_dir.display()));
    assert!(!old_out.status.success(), "pv 0.75.0 rejected");
    assert!(
        String::from_utf8_lossy(&old_out.stderr).contains("provable-contracts-cli >= 0.76"),
        "stderr: {}",
        String::from_utf8_lossy(&old_out.stderr)
    );

    // 5. Valid pv 0.76.0 + contracts/ dir, pv lint fails -> propagates sentinel failure
    let fail_dir = tmp.path().join("bin-fail");
    write_stub(
        &fail_dir,
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'pv 0.76.0'; exit 0; fi\nif [ \"$1\" = lint ] && [ \"$2\" = --help ]; then echo 'Usage: pv lint [OPTIONS] [CONTRACT_DIR]'; exit 0; fi\necho 'STUB_LINT_FAIL' >&2\nexit 1\n",
    );
    let fail_out = run_make(&format!("{}:{sys_path}", fail_dir.display()));
    assert!(!fail_out.status.success(), "pv lint failure propagates");
    assert!(
        String::from_utf8_lossy(&fail_out.stderr).contains("STUB_LINT_FAIL"),
        "stderr: {}",
        String::from_utf8_lossy(&fail_out.stderr)
    );

    // 6. Success paths: 0.76.0 (minimal banner), 0.100.0, and 1.0.0 all pass with exact args
    for (label, ver) in [("076", "0.76.0"), ("0100", "0.100.0"), ("100", "1.0.0")] {
        let iter_log = tmp.path().join(format!("pv-args-{label}.log"));
        let dir = tmp.path().join(format!("bin-ok-{label}"));
        write_stub(
            &dir,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'pv {ver}'; exit 0; fi\nif [ \"$1\" = lint ] && [ \"$2\" = --help ]; then echo 'Usage: pv lint [OPTIONS] [CONTRACT_DIR]'; exit 0; fi\nprintf '%s\\n' \"$*\" > '{}'\nexit 0\n",
                iter_log.display()
            ),
        );
        let ok_out = run_make(&format!("{}:{sys_path}", dir.display()));
        assert!(
            ok_out.status.success(),
            "pv {ver} must succeed: {}",
            String::from_utf8_lossy(&ok_out.stderr)
        );
        assert_eq!(
            std::fs::read_to_string(&iter_log).unwrap().trim(),
            "lint contracts"
        );
    }
}
