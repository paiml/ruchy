//! R1: every package the build resolves is on the allowlist of paiml
//! crates, and comes from crates.io or from a paiml repository.

use ruchy::json::{self, Json};
use std::collections::HashMap;

const LOCK: &str = include_str!("../Cargo.lock");
const ALLOWED: &str = include_str!("../allowlist.txt");

/// What a lock file holds that the allowlist does not let in.
fn problems(lock: &str, allowed: &str) -> Vec<String> {
    let allowed: Vec<&str> = allowed.lines().filter(|l| !l.starts_with('#')).collect();
    let mut out = Vec::new();
    let value = |line: &str, key: &str| {
        let rest = line.strip_prefix(key)?.strip_prefix(" = \"")?;
        Some(rest.strip_suffix('"')?.to_string())
    };
    for line in lock.lines() {
        if let Some(name) = value(line, "name") {
            if !allowed.contains(&name.as_str()) {
                out.push(format!("not on the allowlist: {name}"));
            }
        }
        if let Some(source) = value(line, "source") {
            let ours = source.starts_with("git+https://github.com/paiml/")
                || source == "registry+https://github.com/rust-lang/crates.io-index";
            if !ours {
                out.push(format!("from somewhere else: {source}"));
            }
        }
    }
    out
}

/// Checks `cargo metadata --format-version 1` JSON by mapping every
/// resolved node `id` to its package `name` from `packages[]` (not by
/// parsing the package id string, which omits `name@` when the checkout
/// directory is named after the package, e.g. `path+file:///.../ruchy#5.0.0`).
fn metadata_problems(text: &str, allowed: &str) -> (usize, Vec<String>) {
    let allowed: Vec<&str> = allowed.lines().filter(|l| !l.starts_with('#')).collect();
    let doc = json::read(text).expect("valid cargo metadata json");
    let packages = match doc.get("packages") {
        Some(Json::Array(arr)) => arr,
        _ => panic!("missing packages array in cargo metadata"),
    };
    let mut id_to_name: HashMap<&str, &str> = HashMap::new();
    for pkg in packages {
        let id = pkg.get("id").and_then(Json::as_str).expect("package id");
        let name = pkg
            .get("name")
            .and_then(Json::as_str)
            .expect("package name");
        id_to_name.insert(id, name);
    }
    let nodes = match doc.get("resolve").and_then(|r| r.get("nodes")) {
        Some(Json::Array(arr)) => arr,
        _ => panic!("missing resolve.nodes array in cargo metadata"),
    };
    let mut out = Vec::new();
    for node in nodes {
        let id = node.get("id").and_then(Json::as_str).expect("node id");
        let Some(&name) = id_to_name.get(id) else {
            out.push(format!("resolved id `{id}` missing from packages[]"));
            continue;
        };
        if !allowed.contains(&name) {
            out.push(format!(
                "resolved package `{name}` (id `{id}`) is not on allowlist.txt"
            ));
        }
    }
    (nodes.len(), out)
}

#[test]
fn the_build_resolves_only_allowed_packages() {
    let found = problems(LOCK, ALLOWED);
    assert!(found.is_empty(), "{found:#?}");
    assert!(LOCK.contains("name = \"aprender-solve\""));
}

#[test]
fn a_package_that_is_not_allowed_is_reported() {
    let lock = "[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n\
                source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n\
                [[package]]\nname = \"ruchy\"\nversion = \"5.0.0\"\n";
    assert_eq!(problems(lock, ALLOWED), ["not on the allowlist: serde"]);
    let elsewhere = "[[package]]\nname = \"aprender-solve\"\n\
                     source = \"git+https://example.com/x/aprender?rev=1#1\"\n";
    assert_eq!(
        problems(elsewhere, ALLOWED),
        ["from somewhere else: git+https://example.com/x/aprender?rev=1#1"]
    );
    assert!(problems("[[package]]\nname = \"ruchy\"\n", ALLOWED).is_empty());
}

#[test]
fn metadata_parser_handles_dir_named_after_package() {
    let ok = r#"{
        "packages": [
            {"id": "path+file:///tmp/ruchy#5.0.0", "name": "ruchy"}
        ],
        "resolve": {
            "nodes": [
                {"id": "path+file:///tmp/ruchy#5.0.0"}
            ]
        }
    }"#;
    let (seen, found) = metadata_problems(ok, ALLOWED);
    assert_eq!(seen, 1);
    assert!(found.is_empty(), "{found:#?}");

    let bad = r#"{
        "packages": [
            {"id": "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.0", "name": "serde"}
        ],
        "resolve": {
            "nodes": [
                {"id": "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.0"}
            ]
        }
    }"#;
    let (_, found) = metadata_problems(bad, ALLOWED);
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("`serde`"));
}

/// R1: walks `cargo metadata --locked --format-version 1` for the
/// default build (all targets and dev-dependencies) and verifies every
/// resolved package is on the paiml allowlist.
#[test]
fn cargo_metadata_locked_resolves_only_allowed_packages() {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let out = std::process::Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()
        .expect("cargo metadata");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf8 metadata");
    let (seen, found) = metadata_problems(&text, ALLOWED);
    assert!(found.is_empty(), "{found:#?}");
    assert!(seen >= 6, "expected >= 6 resolved packages, got {seen}");
}

/// Whether the `include` list of a manifest leaves out a file of `tests/`.
fn left_out(manifest: &str, file: &str) -> bool {
    manifest.lines().any(|l| {
        let l = l.trim().trim_end_matches(',').trim_matches('"');
        let Some(pattern) = l.strip_prefix("!tests/") else {
            return false;
        };
        match pattern.split_once('*') {
            Some((start, end)) => file.starts_with(start) && file.ends_with(end),
            None => pattern == file,
        }
    })
}

/// No test in the package names, in a string, a file or folder at the top of the
/// repository that is not in the package, or a file of `lean/asm` that is not.
/// This looks at the text only, and not at its own: `cargo test` in an unpacked
/// package is what shows that all is there.
#[test]
fn a_test_in_the_package_names_no_file_outside_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("the manifest");
    let list = manifest.split("include = [").nth(1).expect("a list");
    let list = &list[..list.find("\n]").expect("its end")];
    let packed = |name: &str| {
        let mut lines = list.lines().filter_map(|l| l.trim().strip_prefix('"'));
        lines.any(|l| {
            let l = l.trim_start_matches('/').trim_end_matches("\",");
            l == name || l.split('/').next() == Some(name) && l.contains('/')
        })
    };
    // `.ruchy` is how a program ends, and those of cargo and git are no files of ours.
    let outside: Vec<String> = std::fs::read_dir(root)
        .expect("the repository")
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| {
            !["target", ".git", ".ruchy"].contains(&&**n) && !n.starts_with("LICENSE") && !packed(n)
        })
        .collect();
    // Only a published package has this file.
    let package = root.join("Cargo.toml.orig").exists() && !root.join("examples").exists();
    assert!(package || outside.len() > 20, "{outside:?}");
    let mut paths = vec![root.join("tests")];
    let (mut seen, mut found) = (0, Vec::new());
    while let Some(path) = paths.pop() {
        if path.is_dir() {
            let entries = std::fs::read_dir(&path).expect("the tests");
            paths.extend(entries.map(|e| e.expect("an entry").path()));
            continue;
        }
        let name = path.strip_prefix(root.join("tests")).expect("a test");
        let name = name.to_string_lossy().into_owned();
        let skip = name == "deps.rs" || left_out(&manifest, &name);
        if !name.ends_with(".rs") || skip {
            continue;
        }
        seen += 1;
        let text = std::fs::read_to_string(&path).expect("a test");
        for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let names = |n: &String| {
                ["\"", "/"].iter().any(|a| {
                    ["\"", "/"]
                        .iter()
                        .any(|b| line.contains(&format!("{a}{n}{b}")))
                })
            };
            let asm = line
                .split("\"lean/asm/")
                .nth(1)
                .and_then(|l| l.split('"').next());
            let asm = asm.is_some_and(|f| !list.contains(&format!("\"/lean/asm/{f}\"")));
            // This one reads them only if they are there.
            let known = name == "prelude_proofs.rs"
                && ["\"CLAUDE.md\",", "\"AGENTS.md\","].contains(&line.trim());
            if !known && (asm || outside.iter().any(names)) {
                found.push(format!("{name}: {}", line.trim()));
            }
        }
    }
    assert!(seen > 40, "only {seen} tests are in the package");
    assert!(found.is_empty(), "{found:#?}");
    assert!(left_out(&manifest, "wave20_suite.rs") && !left_out(&manifest, "deps.rs"));
}
