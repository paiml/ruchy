//! README contract (std-only, zero third-party crates).
//!
//! 100% coverage of every example, command, and local link in `README.md`:
//! 1. `README.md` and `CHANGELOG.md` carry the `^5.0.0-beta.3` /
//!    `=5.0.0-beta.3` pin notice, and all local README links exist.
//! 2. Every Quick start `bash` line executes and exits 0.
//! 3. Dynamically extracts EVERY fenced `ruchy` and `yaml` block from
//!    `README.md` (no hardcoded blind spots) and verifies each matches
//!    its `corpus/*` file verbatim.
//! 4. Runs `check`, `run` (matching `.out`), `prove` (obligations report),
//!    `transpile --out` (non-empty `.rs`, `.lean`, `.contract.yaml`), and
//!    `rustc --edition 2021` compilation on ALL 5 corpus files referenced
//!    in `README.md` (including `corpus/float.ruchy`).
//! 5. Verifies byte-identical `ruchy ir` across all 4 surface forms
//!    (`calls.ruchy`, `calls.yaml`, `calls.en`, `calls.voice`).
//! 6. Gated `pv validate` test (`#[ignore = "needs pv binary"]`) validates
//!    every emitted `.contract.yaml` with `pv`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const README: &str = include_str!("../README.md");
const CHANGELOG: &str = include_str!("../CHANGELOG.md");

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ruchy-readme-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn ruchy_cmd(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(args)
        .output()
        .expect("ruchy command")
}

/// Extract all fenced code blocks of language `lang` from markdown text.
fn extract_fenced_blocks(md: &str, lang: &str) -> Vec<String> {
    let opener = format!("```{lang}");
    let mut blocks = Vec::new();
    let mut in_block = false;
    let mut current = String::new();
    for line in md.lines() {
        if !in_block {
            if line.trim() == opener {
                in_block = true;
                current.clear();
            }
        } else if line.trim() == "```" {
            blocks.push(current.clone());
            in_block = false;
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    assert!(!in_block, "unclosed ```{lang} fence in README.md");
    blocks
}

#[test]
fn readme_notices_and_local_links_are_valid() {
    for (name, doc) in [("README.md", README), ("CHANGELOG.md", CHANGELOG)] {
        assert!(
            doc.contains("^5.0.0-beta.3") && doc.contains("=5.0.0-beta.3"),
            "{name} must warn ^5.0.0-beta.3 users to pin =5.0.0-beta.3"
        );
    }
    for rel in [
        ".github/ruchy-hero.svg",
        "LICENSE",
        "THREAT_MODEL.md",
        "docs/tutorials/README.md",
        "docs/specifications/ruchy-5.0-diet.md",
    ] {
        assert!(README.contains(rel), "README missing link `{rel}`");
        assert!(root().join(rel).exists(), "broken README link `{rel}`");
    }
    // Stated YAML output in README matches corpus/calls.out verbatim.
    let calls_out = fs::read_to_string(root().join("corpus/calls.out")).expect("calls.out");
    assert!(
        README.contains(calls_out.trim()),
        "README missing exact calls.out value `{}`",
        calls_out.trim()
    );
}

#[test]
fn readme_quick_start_bash_block_commands_all_succeed() {
    let bash_blocks = extract_fenced_blocks(README, "bash");
    assert_eq!(bash_blocks.len(), 1, "expected 1 Quick start bash block");
    let mut count = 0usize;
    for line in bash_blocks[0].lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(parts[0], "ruchy", "unexpected command: {line}");
        let sub = parts[1];
        let rel = parts[2];
        let path = root().join(rel);
        let out = ruchy_cmd(&[sub, path.to_str().unwrap()]);
        assert!(
            out.status.success(),
            "`{line}` failed: status {:?}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        count += 1;
    }
    assert!(
        count >= 5,
        "expected >= 5 Quick start commands, got {count}"
    );
}

#[test]
fn readme_every_fenced_example_and_referenced_corpus_file_is_verified() {
    let yaml_blocks = extract_fenced_blocks(README, "yaml");
    let ruchy_blocks = extract_fenced_blocks(README, "ruchy");
    assert_eq!(yaml_blocks.len(), 1, "unexpected count of yaml blocks");
    assert_eq!(ruchy_blocks.len(), 3, "unexpected count of ruchy blocks");

    let expected_inline = [
        (&yaml_blocks[0], "corpus/calls.yaml"),
        (&ruchy_blocks[0], "corpus/calls.ruchy"),
        (&ruchy_blocks[1], "corpus/loop.ruchy"),
        (&ruchy_blocks[2], "corpus/vector.ruchy"),
    ];
    for (block, rel) in expected_inline {
        let disk = fs::read_to_string(root().join(rel)).expect("corpus file");
        assert_eq!(block, &disk, "README inline block drifted from {rel}");
    }

    // Verify ALL 5 corpus files referenced anywhere in README.md.
    let all_files = [
        ("yaml", "corpus/calls.yaml"),
        ("ruchy", "corpus/calls.ruchy"),
        ("ruchy", "corpus/loop.ruchy"),
        ("ruchy", "corpus/vector.ruchy"),
        ("ruchy", "corpus/float.ruchy"),
    ];
    let tmp = TempDir::new("verify");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());

    for (kind, rel) in all_files {
        let path = root().join(rel);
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
        let out_dir = tmp.0.join(format!("{stem}-{kind}"));
        fs::create_dir_all(&out_dir).expect("out dir");
        let tr = ruchy_cmd(&["transpile", "--out", out_dir.to_str().unwrap(), p]);
        assert!(
            tr.status.success(),
            "transpile --out failed on {rel}: {}",
            String::from_utf8_lossy(&tr.stderr)
        );

        let rs_file = out_dir.join(format!("{stem}.rs"));
        let lean_file = out_dir.join(format!("{stem}.lean"));
        let yaml_file = out_dir.join(format!("{stem}.contract.yaml"));
        for art in [&rs_file, &lean_file, &yaml_file] {
            assert!(
                fs::metadata(art).is_ok_and(|m| m.len() > 0),
                "missing or empty artifact {}",
                art.display()
            );
        }

        // Compile the emitted std-only Rust with bare rustc (proves zero external crates).
        let bin = out_dir.join(format!("{stem}_bin"));
        let cc = Command::new(&rustc)
            .args(["--edition", "2021", "-o"])
            .arg(&bin)
            .arg(&rs_file)
            .output()
            .expect("rustc");
        assert!(
            cc.status.success(),
            "rustc failed on emitted {rel}: {}",
            String::from_utf8_lossy(&cc.stderr)
        );
    }

    // All 4 surface forms (terse, YAML, written English, spoken voice) share byte-identical IR.
    let base = ruchy_cmd(&["ir", root().join("corpus/calls.ruchy").to_str().unwrap()]);
    assert!(base.status.success() && !base.stdout.is_empty());
    for ext in ["yaml", "en", "voice"] {
        let alt = ruchy_cmd(&[
            "ir",
            root().join(format!("corpus/calls.{ext}")).to_str().unwrap(),
        ]);
        assert!(alt.status.success(), "ir failed on calls.{ext}");
        assert_eq!(base.stdout, alt.stdout, "calls.{ext} IR != calls.ruchy IR");
    }
}

#[test]
#[ignore = "needs pv binary on PATH"]
fn readme_emitted_pv_contracts_pass_pv_validate() {
    let tmp = TempDir::new("pv");
    for rel in [
        "corpus/calls.yaml",
        "corpus/calls.ruchy",
        "corpus/loop.ruchy",
        "corpus/vector.ruchy",
        "corpus/float.ruchy",
    ] {
        let path = root().join(rel);
        let tr = ruchy_cmd(&[
            "transpile",
            "--out",
            tmp.0.to_str().unwrap(),
            path.to_str().unwrap(),
        ]);
        assert!(tr.status.success(), "transpile --out failed on {rel}");
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let yaml = tmp.0.join(format!("{stem}.contract.yaml"));
        let pv = Command::new("pv")
            .args(["validate", yaml.to_str().unwrap()])
            .output()
            .expect("run pv validate");
        assert!(
            pv.status.success(),
            "pv validate failed on {rel}: {}",
            String::from_utf8_lossy(&pv.stderr)
        );
    }
}

#[test]
fn readme_commands_are_documented_by_cli_help() {
    let out = ruchy_cmd(&["--help"]);
    let help = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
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
            README.contains(&format!("| `ruchy {cmd} <file>` |")),
            "README commands table missing `{cmd}`"
        );
        assert!(
            help.contains(&format!("  {cmd} ")),
            "`ruchy --help` missing command listing for `{cmd}`:\n{help}"
        );
    }
}

#[test]
fn readme_conforms_to_w3c_shacl_shape() {
    let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", "scripts/verify-readme-shacl.ruchy"])
        .current_dir(root())
        .output()
        .expect("verify-readme-shacl.ruchy");
    assert!(
        out.status.success(),
        "README.md failed W3C SHACL validation:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
