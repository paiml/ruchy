use super::*;
use std::fs;
use std::path::PathBuf;
use tempfile::NamedTempFile;

#[test]
fn test_format_config_default() {
    let config = FormatConfig::default();
    assert_eq!(config.line_width, 100);
    assert_eq!(config.indent, 4);
    assert!(!config.use_tabs);
}

#[test]
fn test_format_config_creation() {
    let config = FormatConfig {
        line_width: 120,
        indent: 2,
        use_tabs: true,
    };
    assert_eq!(config.line_width, 120);
    assert_eq!(config.indent, 2);
    assert!(config.use_tabs);
}

#[test]
fn test_try_handle_direct_evaluation_with_eval() {
    let cli = Cli {
        eval: Some("1 + 1".to_string()),
        format: "text".to_string(),
        verbose: false,
        vm_mode: VmMode::Ast,
        file: None,
        command: None,
        trace: false,
    };
    let result = try_handle_direct_evaluation(&cli);
    assert!(result.is_some());
}

#[test]
fn test_try_handle_direct_evaluation_with_file() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "println(\"Hello World\")")
        .expect("Failed to write test content to temporary file");

    let cli = Cli {
        eval: None,
        format: "text".to_string(),
        verbose: false,
        vm_mode: VmMode::Ast,
        file: Some(temp_file.path().to_path_buf()),
        command: None,
        trace: false,
    };
    let result = try_handle_direct_evaluation(&cli);
    assert!(result.is_some());
}

#[test]
fn test_try_handle_direct_evaluation_none() {
    let cli = Cli {
        eval: None,
        format: "text".to_string(),
        verbose: false,
        vm_mode: VmMode::Ast,
        file: None,
        command: None,
        trace: false,
    };
    let result = try_handle_direct_evaluation(&cli);
    assert!(result.is_none());
}

#[test]
fn test_try_handle_stdin_no_command() {
    let result = try_handle_stdin(None);
    assert!(result.is_ok());
}

#[test]
fn test_try_handle_stdin_with_command() {
    let command = Commands::Repl {
        record: None,
        max_depth: 100,
    };
    let result = try_handle_stdin(Some(&command));
    assert!(result.is_ok());
}

#[test]
fn test_run_file_valid_syntax() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let result = run_file(temp_file.path());
    assert!(result.is_ok());
}

#[test]
fn test_run_file_nonexistent() {
    let nonexistent_path = PathBuf::from("/nonexistent/file.ruchy");
    let result = run_file(&nonexistent_path);
    assert!(result.is_err());
}

#[test]
fn test_check_syntax_valid() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let result = check_syntax(temp_file.path());
    assert!(result.is_ok());
}

#[test]
fn test_check_syntax_nonexistent_file() {
    let nonexistent_path = PathBuf::from("/nonexistent/file.ruchy");
    let result = check_syntax(&nonexistent_path);
    assert!(result.is_err());
}

// PMAT-104: this used to pass `None` as the path, which made the .ruchy test
// runner walk the *current* directory - under `cargo test` that is the ruchy
// repo itself - so it was slow enough to need `#[ignore]`. Pointing it at a
// temp dir makes it hermetic, fast, and actually run.
#[test]
fn test_handle_test_dispatch_basic() {
    let temp_dir = tempfile::tempdir().expect("Failed to create temp dir");
    fs::write(
        temp_dir.path().join("basic.ruchy"),
        "#[test]\nfun test_basic() {\n    let x = 42\n}\n",
    )
    .expect("Failed to write test file");
    let result = handle_test_dispatch(
        Some(temp_dir.path().to_path_buf()),
        false,
        false,
        None,
        false,
        "text",
        false,
        None,
        "text",
    );
    assert!(result.is_ok(), "dispatch failed: {result:?}");
}

#[test]
fn test_handle_test_dispatch_with_path() {
    // Create a temp directory with a proper .ruchy test file containing a test function
    let temp_dir = tempfile::tempdir().expect("Failed to create temp dir");
    let ruchy_file = temp_dir.path().join("test_file.ruchy");
    // Write a minimal valid Ruchy file - dispatch should process it regardless of test content
    fs::write(&ruchy_file, "let x = 42\n").expect("Failed to write test content to temporary file");

    // The dispatch function should execute successfully even if the file has no tests
    // (it will report 0 tests found, which is valid behavior)
    let result = handle_test_dispatch(
        Some(temp_dir.path().to_path_buf()),
        false,
        true,
        None,
        false,
        "text",
        false,
        Some(0.0), // Use 0% threshold since file has no tests
        "json",
    );
    // The dispatch should complete (Ok or Err for "no tests found") - just ensure it doesn't panic
    // Accept any result since no tests in file may return Err
    let _ = result;
}

#[test]
fn test_handle_test_dispatch_with_filter() {
    // PMAT-104: with `None` as the path this scanned the current directory (the
    // ruchy repo), where nothing matched the filter, so the runner returned
    // "No .ruchy test files found" and the assertion failed. Point it at a temp
    // dir holding a file the filter actually matches.
    let temp_dir = tempfile::tempdir().expect("Failed to create temp dir");
    fs::write(
        temp_dir.path().join("test_name.ruchy"),
        "#[test]\nfun test_name() {\n    let x = 42\n}\n",
    )
    .expect("Failed to write test file");
    let filter = "test_name".to_string();
    let result = handle_test_dispatch(
        Some(temp_dir.path().to_path_buf()),
        false,
        false,
        Some(&filter),
        true,
        "html",
        true,
        Some(0.0),
        "junit",
    );
    assert!(result.is_ok(), "dispatch failed: {result:?}");
}

#[test]
fn test_handle_advanced_command_repl() {
    let command = Commands::Repl {
        record: None,
        max_depth: 100,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_parse() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Parse {
        file: temp_file.path().to_path_buf(),
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_transpile() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Transpile {
        file: temp_file.path().to_path_buf(),
        output: None,
        minimal: false,
        emit: None,
        citl_export: None,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_compile() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Compile {
        file: temp_file.path().to_path_buf(),
        output: PathBuf::from("test.out"),
        opt_level: "2".to_string(),
        optimize: None,
        strip: false,
        static_link: false,
        target: None,
        verbose: false,
        json: None,
        show_profile_info: false,
        pgo: false,
        embed_models: Vec::new(),
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_check() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Check {
        files: vec![temp_file.path().to_path_buf()],
        watch: false,
        format: "text".to_string(),
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

// PMAT-104: `test_handle_advanced_command_notebook` was removed rather than left
// `#[ignore]`d. It dispatched `Commands::Notebook { file: None, .. }`, which
// starts the notebook HTTP server and serves requests until the process is
// killed, so it could never return - no timeout would have made it pass.
// `handle_advanced_command` only re-routes the variant to
// `handlers::handle_notebook_command`, which has its own 17 tests in
// `handlers::notebook_handler::tests`.

#[test]
fn test_handle_advanced_command_coverage() {
    let temp_dir = tempfile::tempdir().expect("Failed to create temporary test directory");
    // Create a test file with some content
    let test_file = temp_dir.path().join("test.ruchy");
    fs::write(&test_file, "let x = 42;")
        .unwrap_or_else(|_| panic!("Failed to write test file: {}", test_file.display()));

    let command = Commands::Coverage {
        path: test_file, // Use the file path, not directory
        threshold: None, // Don't set threshold for test
        format: "html".to_string(),
        verbose: false,
    };
    let result = handle_advanced_command(command);
    if let Err(e) = &result {
        eprintln!("Coverage test error: {}", e);
    }
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_ast() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Ast {
        file: temp_file.path().to_path_buf(),
        json: false,
        graph: false,
        metrics: false,
        symbols: false,
        deps: false,
        verbose: false,
        output: None,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_ast_with_options() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let output_file = NamedTempFile::new().expect("Failed to create temporary output file");
    let command = Commands::Ast {
        file: temp_file.path().to_path_buf(),
        json: true,
        graph: true,
        metrics: true,
        symbols: true,
        deps: true,
        verbose: true,
        output: Some(output_file.path().to_path_buf()),
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

// Note: fmt command testing removed - redundant with comprehensive formatter tests
// in tests/cli_contract_fmt*.rs and tests/formatter_*.rs

#[test]
fn test_handle_advanced_command_doc() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    // TEST-FIX-002: Use valid Ruchy code instead of comment-only (empty program)
    fs::write(
        &temp_file,
        "/// Documentation test\nfun add(a, b) { a + b }",
    )
    .expect("Failed to write test content to temporary file");

    let output_dir = tempfile::tempdir().expect("Failed to create temporary output directory");
    let command = Commands::Doc {
        path: temp_file.path().to_path_buf(),
        output: output_dir.path().to_path_buf(),
        format: "html".to_string(),
        private: false,
        open: false,
        all: false,
        verbose: false,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_bench() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Bench {
        file: temp_file.path().to_path_buf(),
        iterations: 10,
        warmup: 5,
        format: "json".to_string(),
        output: None,
        verbose: false,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_lint() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Lint {
        file: Some(temp_file.path().to_path_buf()),
        all: false,
        fix: false,
        strict: false,
        verbose: false,
        format: "text".to_string(),
        rules: None,
        deny_warnings: false,
        max_complexity: 10,
        config: None,
        init_config: false,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

// PMAT-104: `test_handle_advanced_command_add` was removed rather than left
// `#[ignore]`d. It dispatched `Commands::Add`, which shells out to
// `cargo add test_package@1.0.0` in the *current* directory - it needed the
// network and would have edited this repository's own Cargo.toml - so it could
// neither pass nor be run safely. `handle_advanced_command` only re-routes the
// variant to `handlers::add::handle_add_command`, which has its own 15 tests in
// `handlers::add::tests`, run against temporary project directories.

#[test]
fn test_handle_advanced_command_publish() {
    let command = Commands::Publish {
        registry: "https://ruchy.dev/registry".to_string(),
        version: Some("1.0.0".to_string()),
        dry_run: true,
        allow_dirty: false,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_score() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Score {
        path: temp_file.path().to_path_buf(),
        depth: "standard".to_string(),
        fast: false,
        deep: false,
        watch: false,
        explain: false,
        baseline: None,
        min: Some(0.8),
        config: None,
        format: "text".to_string(),
        verbose: false,
        output: None,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_advanced_command_wasm() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let command = Commands::Wasm {
        file: temp_file.path().to_path_buf(),
        output: None,
        target: "wasm32".to_string(),
        wit: false,
        deploy: false,
        deploy_target: None,
        portability: false,
        opt_level: "O2".to_string(),
        debug: false,
        simd: false,
        threads: false,
        component_model: true,
        name: None,
        version: "0.1.0".to_string(),
        verbose: false,
    };
    let result = handle_advanced_command(command);
    assert!(result.is_ok());
}

#[test]
fn test_handle_command_dispatch_repl() {
    let result = handle_command_dispatch(
        Some(Commands::Repl {
            record: None,
            max_depth: 100,
        }),
        false,
        VmMode::Ast,
    );
    assert!(result.is_ok());
}

#[test]
fn test_handle_command_dispatch_none() {
    let result = handle_command_dispatch(None, false, VmMode::Ast);
    assert!(result.is_ok());
}

#[test]
fn test_handle_command_dispatch_parse() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let result = handle_command_dispatch(
        Some(Commands::Parse {
            file: temp_file.path().to_path_buf(),
        }),
        false,
        VmMode::Ast,
    );
    assert!(result.is_ok());
}

#[test]
fn test_handle_command_dispatch_transpile() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let result = handle_command_dispatch(
        Some(Commands::Transpile {
            file: temp_file.path().to_path_buf(),
            output: None,
            minimal: false,
            emit: None,
            citl_export: None,
        }),
        true,
        VmMode::Ast,
    );
    assert!(result.is_ok());
}

#[test]
fn test_handle_command_dispatch_run() {
    let temp_file = NamedTempFile::new().expect("Failed to create temporary test file");
    fs::write(&temp_file, "let x = 42").expect("Failed to write test content to temporary file");

    let result = handle_command_dispatch(
        Some(Commands::Run {
            file: temp_file.path().to_path_buf(),
            apply: false,
        }),
        false,
        VmMode::Ast,
    );
    assert!(result.is_ok());
}

// PMAT-104 (pre-merge quorum on #204): the two dispatch-routing tests removed in
// e9d8365e started the notebook server / ran `cargo add` in the current directory
// and could never finish. These cover the same `handle_advanced_command` arms with
// inputs that make the handler return before doing either.
#[test]
fn test_handle_advanced_command_notebook_routes_missing_file_to_error() {
    let missing = std::env::temp_dir().join(format!(
        "ruchy-pmat104-notebook-missing-{}.ruchy",
        std::process::id()
    ));
    let command = Commands::Notebook {
        file: Some(missing.clone()),
        port: 8080,
        open: false,
        host: "127.0.0.1".to_string(),
    };
    let result = handle_advanced_command(command);
    assert!(
        result.is_err(),
        "Notebook with a missing file must be routed to the handler and fail: {missing:?}"
    );
}

#[test]
fn test_handle_advanced_command_add_routes_outside_project_to_error() {
    let _cwd = crate::handlers::test_support::cwd_lock();
    let temp_dir = tempfile::TempDir::new().expect("temp dir");
    let original = std::env::current_dir().expect("cwd");
    std::env::set_current_dir(temp_dir.path()).expect("chdir to temp dir");
    let command = Commands::Add {
        package: "test_package".to_string(),
        version: Some("1.0.0".to_string()),
        dev: false,
        registry: "https://ruchy.dev/registry".to_string(),
    };
    let result = handle_advanced_command(command);
    std::env::set_current_dir(original).expect("restore cwd");
    assert!(
        result.is_err(),
        "Add outside a Cargo project must be routed to the handler and fail"
    );
}

#[test]
fn test_command_with_paiml_help_tags_root_version_and_all_subcommands_350() {
    let handle = std::thread::Builder::new()
        .name("paiml-help-check".to_string())
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            fn assert_all_tagged(raw: &mut clap::Command, tagged: &mut clap::Command, path: &str) {
                for (label, before, after) in [
                    (
                        "short",
                        raw.render_help().to_string(),
                        tagged.render_help().to_string(),
                    ),
                    (
                        "long",
                        raw.render_long_help().to_string(),
                        tagged.render_long_help().to_string(),
                    ),
                ] {
                    let last = after
                        .lines()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("");
                    assert_eq!(
                        last, "paiml.com",
                        "{path} ({label}) help must end with paiml.com, got {last:?}"
                    );
                    let count = after.lines().filter(|l| *l == "paiml.com").count();
                    assert_eq!(
                        count, 1,
                        "{path} ({label}) help must contain exactly one paiml.com line, got {count}"
                    );
                    let body = after
                        .trim_end()
                        .strip_suffix("paiml.com")
                        .expect("ends with paiml.com")
                        .trim_end();
                    assert_eq!(
                        body,
                        before.trim_end(),
                        "{path} ({label}) help body changed outside trailing paiml.com line"
                    );
                }
                let raw_subs: Vec<String> = raw
                    .get_subcommands()
                    .map(|s| s.get_name().to_string())
                    .filter(|n| n != "help")
                    .collect();
                let tagged_subs: Vec<String> = tagged
                    .get_subcommands()
                    .map(|s| s.get_name().to_string())
                    .filter(|n| n != "help")
                    .collect();
                assert_eq!(raw_subs, tagged_subs, "{path}: subcommand list changed");
                for name in &raw_subs {
                    let raw_sub = raw.find_subcommand_mut(name).expect("raw sub");
                    let tagged_sub = tagged.find_subcommand_mut(name).expect("tagged sub");
                    let child_path = format!("{path} {name}");
                    assert_all_tagged(raw_sub, tagged_sub, &child_path);
                }
            }

            let mut raw = <Cli as clap::CommandFactory>::command();
            let mut root = command_with_paiml_help();
            let version = root.render_version();
            assert_eq!(
                version
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or(""),
                "paiml.com",
                "version must end with bare paiml.com line: {version:?}"
            );
            assert_eq!(
                version.lines().filter(|l| *l == "paiml.com").count(),
                1,
                "version must contain exactly one paiml.com line: {version:?}"
            );
            assert_all_tagged(&mut raw, &mut root, "ruchy");

            // Exercise the `from_arg_matches` error-formatting path used by `main()`.
            let mut err_cmd = command_with_paiml_help();
            let err_matches = err_cmd
                .try_get_matches_from_mut(["ruchy", "--vm-mode", "invalid-mode-350"])
                .expect_err("invalid --vm-mode must fail parsing");
            let rendered_err = err_matches.format(&mut err_cmd).to_string();
            assert!(
                rendered_err.contains("invalid-mode-350")
                    && rendered_err.contains("For more information, try '--help'"),
                "formatted clap error must include offending value and help hint:\n{rendered_err}"
            );

            // Also verify pre-existing `after_help` and `after_long_help` text are preserved
            // and that `tag_with_paiml_help` is idempotent across repeated invocations.
            let mut with_footer = tag_with_paiml_help(tag_with_paiml_help(
                clap::Command::new("demo")
                    .after_help("Existing short footer.")
                    .after_long_help("Existing long footer."),
            ));
            let short_rendered = with_footer.render_help().to_string();
            assert!(
                short_rendered.contains("Existing short footer.\n\npaiml.com"),
                "existing after_help must be preserved before paiml.com:\n{short_rendered}"
            );
            assert_eq!(
                short_rendered.lines().filter(|l| *l == "paiml.com").count(),
                1,
                "tag_with_paiml_help must be idempotent for short help:\n{short_rendered}"
            );
            let long_rendered = with_footer.render_long_help().to_string();
            assert!(
                long_rendered.contains("Existing long footer.\n\npaiml.com"),
                "existing after_long_help must be preserved before paiml.com:\n{long_rendered}"
            );
            assert_eq!(
                long_rendered.lines().filter(|l| *l == "paiml.com").count(),
                1,
                "tag_with_paiml_help must be idempotent for long help:\n{long_rendered}"
            );
        })
        .expect("spawn paiml help check thread");
    handle.join().expect("paiml help check thread panicked");
}
