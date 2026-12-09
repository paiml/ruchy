//! Issue #350: `ruchy --help` and `ruchy --version` (and subcommand `--help`)
//! end with one bare `paiml.com` line, plain text, with zero network calls.

use std::process::Command;

fn ruchy_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ruchy")
}

fn validate_one_paiml_line(text: &str, what: &str) -> Result<(), String> {
    if text.contains('\x1b') {
        return Err(format!("{what}: output must not contain ANSI escape codes"));
    }
    let last = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    if last != "paiml.com" {
        return Err(format!("{what}: last line must be paiml.com, got {last:?}"));
    }
    let count = text.lines().filter(|l| *l == "paiml.com").count();
    if count != 1 {
        return Err(format!(
            "{what}: expected exactly one paiml.com line, got {count}"
        ));
    }
    Ok(())
}

fn run_ruchy(args: &[&str]) -> (String, String) {
    let out = Command::new(ruchy_bin())
        .args(args)
        .output()
        .expect("invoke ruchy binary");
    assert!(
        out.status.success(),
        "ruchy {:?} exited non-zero: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    (
        String::from_utf8(out.stdout).expect("utf8 stdout"),
        String::from_utf8(out.stderr).expect("utf8 stderr"),
    )
}

#[test]
fn test_c1_validator_rejects_zero_and_duplicate_paiml_lines_350() {
    assert!(validate_one_paiml_line("ruchy 5.0.0\n", "zero").is_err());
    assert!(validate_one_paiml_line("ruchy 5.0.0\npaiml.com\npaiml.com\n", "two").is_err());
    assert!(validate_one_paiml_line("ruchy 5.0.0\n\x1b[32mpaiml.com\x1b[0m\n", "ansi").is_err());
    assert!(validate_one_paiml_line("ruchy 5.0.0\npaiml.com\n", "one").is_ok());
}

#[test]
fn test_c1_root_help_and_version_end_with_paiml_line_350() {
    for flag in ["--help", "-h", "--version", "-V"] {
        let (stdout, stderr) = run_ruchy(&[flag]);
        assert!(stderr.is_empty(), "{flag}: unexpected stderr: {stderr:?}");
        if let Err(msg) = validate_one_paiml_line(&stdout, flag) {
            panic!("{msg}\n--- stdout ---\n{stdout}");
        }
    }

    let (ver, _) = run_ruchy(&["--version"]);
    let first = ver.lines().next().unwrap_or("");
    assert!(
        first.starts_with(&format!("ruchy {}", env!("CARGO_PKG_VERSION"))),
        "version line lost: {first:?}"
    );
}

#[test]
fn test_c1_subcommand_help_ends_with_paiml_line_350() {
    for args in [
        &["help"][..],
        &["help", "run"][..],
        &["run", "--help"][..],
        &["check", "--help"][..],
        &["compile", "--help"][..],
        &["test", "--help"][..],
        &["repl", "--help"][..],
        &["vocab", "--help"][..],
        &["vocab", "help"][..],
        &["vocab", "list", "--help"][..],
    ] {
        let (stdout, stderr) = run_ruchy(args);
        assert!(stderr.is_empty(), "{args:?}: unexpected stderr: {stderr:?}");
        let label = args.join(" ");
        if let Err(msg) = validate_one_paiml_line(&stdout, &label) {
            panic!("{msg}\n--- stdout ---\n{stdout}");
        }
    }

    // Verify `help help` keeps clap's default `[COMMAND]...` shape (no premature build() expansion).
    let (help_help, stderr) = run_ruchy(&["help", "help"]);
    assert!(stderr.is_empty(), "help help unexpected stderr: {stderr:?}");
    assert!(
        help_help.contains("[COMMAND]..."),
        "help help must preserve clap's [COMMAND]... argument shape:\n{help_help}"
    );
    assert!(
        !help_help.contains("\nCommands:\n"),
        "help help must not expand into a Commands list:\n{help_help}"
    );
}

#[test]
fn test_c1_normal_and_json_output_omit_paiml_line_350() {
    for args in [
        &["-e", "1 + 2"][..],
        &["-e", "1 + 2", "--format", "json"][..],
    ] {
        let (stdout, stderr) = run_ruchy(args);
        assert!(
            !stdout.contains("paiml.com") && !stderr.contains("paiml.com"),
            "{args:?} must not emit paiml.com: stdout={stdout:?} stderr={stderr:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_c2_help_and_version_make_no_network_calls_350() {
    // C2 requires failing on ANY socket attempt; `unshare -rn` alone cannot catch
    // a swallowed ENETUNREACH, so require live `strace` syscall tracing here
    // (probing ptrace permission first for a clear diagnostic if ptrace is blocked).
    let strace_probe = Command::new("strace")
        .args(["-f", "-e", "trace=socket", "--", "true"])
        .output()
        .expect("strace must be installed to enforce C2 zero-socket contract");
    assert!(
        strace_probe.status.success(),
        "C2 requires working strace ptrace tracing (cannot fall back to unshare-only): {}",
        String::from_utf8_lossy(&strace_probe.stderr)
    );

    for flag in ["--help", "--version"] {
        let out = Command::new("strace")
            .args([
                "-f",
                "-e",
                "trace=socket,connect,sendto,recvfrom,bind",
                "--",
                ruchy_bin(),
                flag,
            ])
            .output()
            .expect("run strace on ruchy");
        assert!(out.status.success(), "strace ruchy {flag} failed");
        let stdout = String::from_utf8(out.stdout).expect("utf8 stdout");
        let trace = String::from_utf8_lossy(&out.stderr);
        if let Err(msg) = validate_one_paiml_line(&stdout, flag) {
            panic!("{msg}\n--- stdout ---\n{stdout}");
        }
        let net_calls: Vec<&str> = trace
            .lines()
            .filter(|l| {
                l.contains("socket(")
                    || l.contains("connect(")
                    || l.contains("sendto(")
                    || l.contains("recvfrom(")
                    || l.contains("bind(")
            })
            .collect();
        assert!(
            net_calls.is_empty(),
            "C2 violation: ruchy {flag} attempted network syscall(s): {net_calls:?}"
        );
    }

    // Additionally verify offline execution inside an isolated network namespace when available.
    let has_unshare_rn = Command::new("unshare")
        .args(["-rn", "true"])
        .output()
        .is_ok_and(|o| o.status.success());

    if has_unshare_rn {
        for flag in ["--help", "--version"] {
            let out = Command::new("unshare")
                .args(["-rn", "--", ruchy_bin(), flag])
                .output()
                .expect("run ruchy in no-network namespace");
            assert!(
                out.status.success(),
                "unshare -rn ruchy {flag} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout = String::from_utf8(out.stdout).expect("utf8 stdout");
            if let Err(msg) = validate_one_paiml_line(&stdout, flag) {
                panic!("{msg}\n--- stdout ---\n{stdout}");
            }
        }
    }
}
