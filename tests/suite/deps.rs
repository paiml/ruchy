//! R1: a build of ruchy needs no package but ruchy. Every package its tests
//! resolve is on the allowlist of paiml crates, and comes from crates.io or
//! from a paiml repository.

use ruchy::json::{self, Json};
use std::collections::HashMap;

const LOCK: &str = include_str!("../../Cargo.lock");
const ALLOWED: &str = include_str!("../../allowlist.txt");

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

/// What is wrong with the dependencies `ruchy` declares in the JSON of
/// `cargo metadata`, for any target: a build must need none, and the tests
/// must need the packages of the allowlist and no other.
fn declared_problems(text: &str, allowed: &str) -> Vec<String> {
    let doc = json::read(text).expect("valid cargo metadata json");
    let Some(Json::Array(packages)) = doc.get("packages") else {
        panic!("missing packages array in cargo metadata");
    };
    let named = |p: &Json, name: &str| p.get("name").and_then(Json::as_str) == Some(name);
    let ruchy = packages.iter().find(|p| named(p, "ruchy"));
    let Some(Json::Array(declared)) = ruchy.expect("ruchy").get("dependencies") else {
        panic!("missing dependencies of ruchy in cargo metadata");
    };
    let mut wanted: Vec<&str> = (allowed.lines())
        .filter(|l| !l.starts_with('#') && *l != "ruchy")
        .collect();
    let mut out = Vec::new();
    for dependency in declared {
        let name = dependency.get("name").and_then(Json::as_str).expect("name");
        // A normal dependency has the kind `null`.
        match dependency.get("kind").and_then(Json::as_str) {
            Some("dev") => match wanted.iter().position(|w| *w == name) {
                Some(at) => drop(wanted.remove(at)),
                None => out.push(format!("a test needs {name}, and must not")),
            },
            kind => out.push(format!(
                "a build needs {name} ({})",
                kind.unwrap_or("normal")
            )),
        }
    }
    out.extend(wanted.iter().map(|w| format!("no test needs {w}")));
    out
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
    let found = declared_problems(&text, ALLOWED);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_dependency_of_the_build_is_reported() {
    let declares = |dependencies: &str| {
        let text =
            format!(r#"{{"packages": [{{"name": "ruchy", "dependencies": [{dependencies}]}}]}}"#);
        declared_problems(&text, "# paiml\naprender-fft\nruchy\n")
    };
    let dev = r#"{"name": "aprender-fft", "kind": "dev", "target": null}"#;
    assert!(declares(dev).is_empty());
    assert_eq!(declares(""), ["no test needs aprender-fft"]);
    for (kind, said) in [("null", "normal"), (r#""build""#, "build")] {
        for target in ["null", r#""cfg(windows)""#] {
            let more =
                format!(r#"{dev}, {{"name": "aprender-fft", "kind": {kind}, "target": {target}}}"#);
            assert_eq!(
                declares(&more),
                [format!("a build needs aprender-fft ({said})")]
            );
        }
    }
    let other = format!(r#"{dev}, {{"name": "serde", "kind": "dev", "target": null}}"#);
    assert_eq!(declares(&other), ["a test needs serde, and must not"]);
}
