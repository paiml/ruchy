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

fn parse_declared_subcommands(help_output: &str) -> Vec<String> {
    help_output
        .lines()
        .skip_while(|l| *l != "Commands:")
        .skip(1)
        .take_while(|l| !l.is_empty() && l.starts_with(' '))
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

fn assert_ruchy_paiml_ok(args: &[&str]) -> String {
    let (stdout, err) = run_ruchy(args);
    assert!(err.is_empty(), "{args:?}: unexpected stderr: {err:?}");
    let label = args.join(" ");
    if let Err(msg) = validate_one_paiml_line(&stdout, &label) {
        panic!("{msg}\n--- stdout ---\n{stdout}");
    }
    stdout
}

fn crawl_subcommand_tree(prefix: &[String], visited: &mut usize, nested_visited: &mut usize) {
    let mut help_args: Vec<&str> = prefix.iter().map(String::as_str).collect();
    help_args.push("--help");
    let help_out = assert_ruchy_paiml_ok(&help_args);

    let mut short_args: Vec<&str> = prefix.iter().map(String::as_str).collect();
    short_args.push("-h");
    assert_ruchy_paiml_ok(&short_args);

    for sub in parse_declared_subcommands(&help_out) {
        *visited += 1;
        if !prefix.is_empty() {
            *nested_visited += 1;
        }
        let mut child = prefix.to_vec();
        child.push(sub);
        crawl_subcommand_tree(&child, visited, nested_visited);
    }
}

#[test]
fn test_c1_subcommand_help_ends_with_paiml_line_350() {
    // Recursively crawl every visible subcommand at every depth from `ruchy --help`,
    // exercising BOTH `--help` and `-h` through real CLI argument parsing.
    let mut visited = 0usize;
    let mut nested_visited = 0usize;
    crawl_subcommand_tree(&[], &mut visited, &mut nested_visited);
    assert!(
        visited >= 25 && nested_visited >= 10,
        "expected >= 25 total and >= 10 nested subcommands crawled, got total={visited} nested={nested_visited}"
    );

    // Exercise `help` dispatch forms.
    for args in [&["help"][..], &["help", "run"][..], &["vocab", "help"][..]] {
        assert_ruchy_paiml_ok(args);
    }

    // Verify `help help` keeps clap's default `[COMMAND]...` shape (clap auto-generates
    // the meta-command `help` during parsing, so it is intentionally untagged).
    let (help_help, err) = run_ruchy(&["help", "help"]);
    assert!(err.is_empty(), "help help unexpected stderr: {err:?}");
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
fn test_c1_invalid_cli_args_render_error_cleanly_350() {
    for bad_args in [
        &["--unknown-flag-350"][..],
        &["--vm-mode", "not-a-valid-vm-mode-350"][..],
    ] {
        let out = Command::new(ruchy_bin())
            .args(bad_args)
            .output()
            .expect("invoke ruchy binary with invalid args");
        assert!(
            !out.status.success(),
            "ruchy {bad_args:?} should fail on invalid CLI arguments"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("error:")
                && (stderr.contains("Usage:") || stderr.contains("For more information")),
            "ruchy {bad_args:?} should render clap error to stderr, got:\n{stderr}"
        );
    }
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
fn assert_strace_zero_network(flag: &str) {
    let out = Command::new("strace")
        .args(["-f", "-e", "trace=%network", "--", ruchy_bin(), flag])
        .output()
        .expect("run strace on ruchy");
    assert!(out.status.success(), "strace ruchy {flag} failed");
    let stdout = String::from_utf8(out.stdout).expect("utf8 stdout");
    let trace = String::from_utf8_lossy(&out.stderr);
    if let Err(msg) = validate_one_paiml_line(&stdout, flag) {
        panic!("{msg}\n--- stdout ---\n{stdout}");
    }
    // Under `-e trace=%network`, every traced syscall line contains `(`;
    // process lifecycle lines (`+++ exited with 0 +++`, `--- SIG... ---`) do not.
    let net_calls: Vec<&str> = trace.lines().filter(|l| l.contains('(')).collect();
    assert!(
        net_calls.is_empty(),
        "C2 violation: ruchy {flag} attempted network syscall(s): {net_calls:?}"
    );
}

#[cfg(target_os = "linux")]
fn assert_unshare_offline_ok(flag: &str) {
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

#[cfg(target_os = "linux")]
#[test]
fn test_c2_help_and_version_make_no_network_calls_350() {
    // C2 requires failing on ANY network syscall (`trace=%network` covers socket,
    // connect, sendto, sendmsg, sendmmsg, recvfrom, recvmsg, recvmmsg, bind, etc.).
    // `unshare -rn` alone cannot catch a swallowed ENETUNREACH, so require live
    // `strace` syscall tracing here.
    let strace_probe = Command::new("strace")
        .args(["-f", "-e", "trace=%network", "--", "true"])
        .output()
        .expect("strace must be installed to enforce C2 zero-network-syscall contract");
    assert!(
        strace_probe.status.success(),
        "C2 requires working strace ptrace tracing (cannot fall back to unshare-only): {}",
        String::from_utf8_lossy(&strace_probe.stderr)
    );

    for flag in ["--help", "-h", "--version", "-V"] {
        assert_strace_zero_network(flag);
    }

    // Additionally verify offline execution inside an isolated network namespace when available.
    if Command::new("unshare")
        .args(["-rn", "true"])
        .output()
        .is_ok_and(|o| o.status.success())
    {
        for flag in ["--help", "-h", "--version", "-V"] {
            assert_unshare_offline_ok(flag);
        }
    }
}
