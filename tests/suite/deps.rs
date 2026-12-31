//! Zero-dependency policy: a build of `ruchy` needs no package but `ruchy`,
//! workspace leaf crates (`ruchy-cot`, `ruchy-embed`, `ruchy-lean-bundle`,
//! `ruchy-lower`, `ruchy-quant`) have zero dependencies total (neither normal,
//! build, nor dev), and every package resolved by the workspace tests is on
//! `allowlist.txt` and comes from crates.io or a paiml repository.

use ruchy::json::{self, Json};
use std::collections::HashMap;
use std::path::Path;

const LOCK: &str = include_str!("../../Cargo.lock");
const ALLOWED: &str = include_str!("../../allowlist.txt");

const WORKSPACE_CRATES: [&str; 15] = [
    "ruchy",
    "ruchy-cot",
    "ruchy-embed",
    "ruchy-grammar-oracle",
    "ruchy-kernels",
    "ruchy-lambda-abi",
    "ruchy-lean-bundle",
    "ruchy-lower",
    "ruchy-oracle",
    "ruchy-prof",
    "ruchy-quant",
    "ruchy-replace-audit",
    "ruchy-sealed-bench",
    "ruchy-self-check",
    "ruchy-session",
];
const ZERO_DEP_LEAVES: [&str; 14] = [
    "ruchy-cot",
    "ruchy-embed",
    "ruchy-grammar-oracle",
    "ruchy-kernels",
    "ruchy-lambda-abi",
    "ruchy-lean-bundle",
    "ruchy-lower",
    "ruchy-oracle",
    "ruchy-prof",
    "ruchy-quant",
    "ruchy-replace-audit",
    "ruchy-sealed-bench",
    "ruchy-self-check",
    "ruchy-session",
];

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

/// What is wrong with the dependencies `ruchy` and zero-dep workspace leaves
/// (`ruchy-cot`, `ruchy-embed`, `ruchy-lean-bundle`, `ruchy-lower`,
/// `ruchy-quant`) declare in the JSON of `cargo metadata`, for any target:
/// - `ruchy`: a build must need none, and the tests must need the paiml
///   packages of the allowlist and no other.
/// - each crate in `ZERO_DEP_LEAVES` (when present in workspace metadata): must
///   declare zero dependencies total (normal, dev, or build).
fn declared_problems(text: &str, allowed: &str) -> Vec<String> {
    let doc = json::read(text).expect("valid cargo metadata json");
    let Some(Json::Array(packages)) = doc.get("packages") else {
        panic!("missing packages array in cargo metadata");
    };
    let named = |p: &Json, name: &str| p.get("name").and_then(Json::as_str) == Some(name);
    let mut out = Vec::new();

    match packages.iter().find(|p| named(p, "ruchy")) {
        None => out.push("missing package `ruchy` in cargo metadata".to_string()),
        Some(ruchy) => {
            let Some(Json::Array(declared)) = ruchy.get("dependencies") else {
                panic!("missing dependencies of ruchy in cargo metadata");
            };
            let mut wanted: Vec<&str> = allowed
                .lines()
                .filter(|l| !l.starts_with('#') && !WORKSPACE_CRATES.contains(l))
                .collect();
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
        }
    }

    for leaf in ZERO_DEP_LEAVES {
        if let Some(pkg) = packages.iter().find(|p| named(p, leaf)) {
            let Some(Json::Array(declared)) = pkg.get("dependencies") else {
                panic!("missing dependencies of {leaf} in cargo metadata");
            };
            for dependency in declared {
                let name = dependency.get("name").and_then(Json::as_str).expect("name");
                let kind = dependency
                    .get("kind")
                    .and_then(Json::as_str)
                    .unwrap_or("normal");
                out.push(format!("{leaf} must have 0 deps, found {name} ({kind})"));
            }
        }
    }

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
    assert!(problems("[[package]]\nname = \"ruchy-cot\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-embed\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-grammar-oracle\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-kernels\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-lambda-abi\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-lean-bundle\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-lower\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-oracle\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-prof\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-quant\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-replace-audit\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-sealed-bench\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-self-check\"\n", ALLOWED).is_empty());
    assert!(problems("[[package]]\nname = \"ruchy-session\"\n", ALLOWED).is_empty());
}

#[test]
fn metadata_parser_handles_dir_named_after_package() {
    let ok = r#"{
        "packages": [
            {"id": "path+file:///tmp/ruchy#5.0.0", "name": "ruchy"},
            {"id": "path+file:///tmp/ruchy/crates/ruchy-embed#0.1.0", "name": "ruchy-embed"},
            {"id": "path+file:///tmp/ruchy/crates/ruchy-lean-bundle#0.1.0", "name": "ruchy-lean-bundle"},
            {"id": "path+file:///tmp/ruchy/crates/ruchy-quant#0.1.0", "name": "ruchy-quant"}
        ],
        "resolve": {
            "nodes": [
                {"id": "path+file:///tmp/ruchy#5.0.0"},
                {"id": "path+file:///tmp/ruchy/crates/ruchy-embed#0.1.0"},
                {"id": "path+file:///tmp/ruchy/crates/ruchy-lean-bundle#0.1.0"},
                {"id": "path+file:///tmp/ruchy/crates/ruchy-quant#0.1.0"}
            ]
        }
    }"#;
    let (seen, found) = metadata_problems(ok, ALLOWED);
    assert_eq!(seen, 4);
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

/// Walks `cargo metadata --locked --format-version 1` for the workspace
/// (all targets and dev-dependencies) and verifies every resolved package is
/// on the allowlist, `ruchy` has zero build dependencies, and `ruchy-embed`
/// has zero dependencies total.
#[test]
fn cargo_metadata_locked_resolves_only_allowed_packages() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = root.join("Cargo.toml");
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
    let has_cot = root.join("crates/ruchy-cot/Cargo.toml").exists();
    let has_embed = root.join("crates/ruchy-embed/Cargo.toml").exists();
    let has_grammar = root.join("crates/ruchy-grammar-oracle/Cargo.toml").exists();
    let has_kernels = root.join("crates/ruchy-kernels/Cargo.toml").exists();
    let has_lambda_abi = root.join("crates/ruchy-lambda-abi/Cargo.toml").exists();
    let has_lean_bundle = root.join("crates/ruchy-lean-bundle/Cargo.toml").exists();
    let has_lower = root.join("crates/ruchy-lower/Cargo.toml").exists();
    let has_oracle = root.join("crates/ruchy-oracle/Cargo.toml").exists();
    let has_prof = root.join("crates/ruchy-prof/Cargo.toml").exists();
    let has_quant = root.join("crates/ruchy-quant/Cargo.toml").exists();
    let has_replace_audit = root.join("crates/ruchy-replace-audit/Cargo.toml").exists();
    let has_sealed_bench = root.join("crates/ruchy-sealed-bench/Cargo.toml").exists();
    let has_self_check = root.join("crates/ruchy-self-check/Cargo.toml").exists();
    let has_session = root.join("crates/ruchy-session/Cargo.toml").exists();
    let min_pkgs = 6
        + usize::from(has_cot)
        + usize::from(has_embed)
        + usize::from(has_grammar)
        + usize::from(has_kernels)
        + usize::from(has_lambda_abi)
        + usize::from(has_lean_bundle)
        + usize::from(has_lower)
        + usize::from(has_oracle)
        + usize::from(has_prof)
        + usize::from(has_quant)
        + usize::from(has_replace_audit)
        + usize::from(has_sealed_bench)
        + usize::from(has_self_check)
        + usize::from(has_session);
    assert!(
        seen >= min_pkgs,
        "expected >= {min_pkgs} resolved packages, got {seen}"
    );
    if has_cot {
        assert!(
            text.contains("\"name\":\"ruchy-cot\"") || text.contains("\"name\": \"ruchy-cot\""),
            "workspace metadata must include ruchy-cot"
        );
    }
    if has_embed {
        assert!(
            text.contains("\"name\":\"ruchy-embed\"") || text.contains("\"name\": \"ruchy-embed\""),
            "workspace metadata must include ruchy-embed"
        );
    }
    if has_grammar {
        assert!(
            text.contains("\"name\":\"ruchy-grammar-oracle\"")
                || text.contains("\"name\": \"ruchy-grammar-oracle\""),
            "workspace metadata must include ruchy-grammar-oracle"
        );
    }
    if has_kernels {
        assert!(
            text.contains("\"name\":\"ruchy-kernels\"")
                || text.contains("\"name\": \"ruchy-kernels\""),
            "workspace metadata must include ruchy-kernels"
        );
    }
    if has_lambda_abi {
        assert!(
            text.contains("\"name\":\"ruchy-lambda-abi\"")
                || text.contains("\"name\": \"ruchy-lambda-abi\""),
            "workspace metadata must include ruchy-lambda-abi"
        );
    }
    if has_lean_bundle {
        assert!(
            text.contains("\"name\":\"ruchy-lean-bundle\"")
                || text.contains("\"name\": \"ruchy-lean-bundle\""),
            "workspace metadata must include ruchy-lean-bundle"
        );
    }
    if has_lower {
        assert!(
            text.contains("\"name\":\"ruchy-lower\"") || text.contains("\"name\": \"ruchy-lower\""),
            "workspace metadata must include ruchy-lower"
        );
    }
    if has_prof {
        assert!(
            text.contains("\"name\":\"ruchy-prof\"") || text.contains("\"name\": \"ruchy-prof\""),
            "workspace metadata must include ruchy-prof"
        );
    }
    if has_quant {
        assert!(
            text.contains("\"name\":\"ruchy-quant\"") || text.contains("\"name\": \"ruchy-quant\""),
            "workspace metadata must include ruchy-quant"
        );
    }
    if has_replace_audit {
        assert!(
            text.contains("\"name\":\"ruchy-replace-audit\"")
                || text.contains("\"name\": \"ruchy-replace-audit\""),
            "workspace metadata must include ruchy-replace-audit"
        );
    }
    if has_sealed_bench {
        assert!(
            text.contains("\"name\":\"ruchy-sealed-bench\"")
                || text.contains("\"name\": \"ruchy-sealed-bench\""),
            "workspace metadata must include ruchy-sealed-bench"
        );
    }
    if has_self_check {
        assert!(
            text.contains("\"name\":\"ruchy-self-check\"")
                || text.contains("\"name\": \"ruchy-self-check\""),
            "workspace metadata must include ruchy-self-check"
        );
    }
    if has_session {
        assert!(
            text.contains("\"name\":\"ruchy-session\"")
                || text.contains("\"name\": \"ruchy-session\""),
            "workspace metadata must include ruchy-session"
        );
    }
    if has_oracle {
        assert!(
            text.contains("\"name\":\"ruchy-oracle\"")
                || text.contains("\"name\": \"ruchy-oracle\""),
            "workspace metadata must include ruchy-oracle"
        );
    }
    let found = declared_problems(&text, ALLOWED);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_dependency_of_the_build_is_reported() {
    let declares = |dependencies: &str| {
        let text =
            format!(r#"{{"packages": [{{"name": "ruchy", "dependencies": [{dependencies}]}}]}}"#);
        declared_problems(
            &text,
            "# paiml\naprender-fft\nruchy\nruchy-embed\nruchy-lean-bundle\n",
        )
    };
    let dev = r#"{"name": "aprender-fft", "kind": "dev", "target": null}"#;
    assert!(declares(dev).is_empty());
    // Missing-crate negative test: allowlisted dev-dep not declared.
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
    // Planted-crate negative test: non-allowlisted dev-dep declared.
    let other = format!(r#"{dev}, {{"name": "serde", "kind": "dev", "target": null}}"#);
    assert_eq!(declares(&other), ["a test needs serde, and must not"]);
}

#[test]
fn workspace_leaf_dependency_and_missing_package_negative_tests() {
    let allowed = "# paiml\naprender-fft\nruchy\nruchy-cot\nruchy-embed\nruchy-kernels\nruchy-lambda-abi\nruchy-lean-bundle\nruchy-lower\nruchy-oracle\nruchy-prof\nruchy-quant\nruchy-replace-audit\nruchy-sealed-bench\nruchy-self-check\nruchy-session\n";
    let dev = r#"{"name": "aprender-fft", "kind": "dev", "target": null}"#;

    // Clean workspace: ruchy has only allowed dev-dep, zero-dep leaves have 0 deps.
    let clean = format!(
        r#"{{"packages": [
            {{"name": "ruchy", "dependencies": [{dev}]}},
            {{"name": "ruchy-cot", "dependencies": []}},
            {{"name": "ruchy-embed", "dependencies": []}},
            {{"name": "ruchy-kernels", "dependencies": []}},
            {{"name": "ruchy-lambda-abi", "dependencies": []}},
            {{"name": "ruchy-lean-bundle", "dependencies": []}},
            {{"name": "ruchy-lower", "dependencies": []}},
            {{"name": "ruchy-oracle", "dependencies": []}},
            {{"name": "ruchy-prof", "dependencies": []}},
            {{"name": "ruchy-quant", "dependencies": []}},
            {{"name": "ruchy-replace-audit", "dependencies": []}},
            {{"name": "ruchy-sealed-bench", "dependencies": []}},
            {{"name": "ruchy-self-check", "dependencies": []}},
            {{"name": "ruchy-session", "dependencies": []}}
        ]}}"#
    );
    assert!(declared_problems(&clean, allowed).is_empty());

    // Planted-crate negative tests on each zero-dep leaf (normal, dev, build).
    for leaf in ZERO_DEP_LEAVES {
        for (kind, label) in [
            ("null", "normal"),
            (r#""dev""#, "dev"),
            (r#""build""#, "build"),
        ] {
            let planted = format!(
                r#"{{"packages": [
                    {{"name": "ruchy", "dependencies": [{dev}]}},
                    {{"name": "{leaf}", "dependencies": [{{"name": "serde", "kind": {kind}}}]}}
                ]}}"#
            );
            assert_eq!(
                declared_problems(&planted, allowed),
                [format!("{leaf} must have 0 deps, found serde ({label})")]
            );
        }
    }

    // Missing-package negative test: ruchy absent from metadata.
    let missing = r#"{"packages": [{"name": "ruchy-embed", "dependencies": []}, {"name": "ruchy-lean-bundle", "dependencies": []}]}"#;
    assert_eq!(
        declared_problems(missing, allowed),
        ["missing package `ruchy` in cargo metadata"]
    );
}

#[test]
fn ruchy_cot_dependency_negative_tests() {
    let allowed = "# paiml\naprender-fft\nruchy\nruchy-cot\nruchy-embed\nruchy-lower\n";
    let dev = r#"{"name": "aprender-fft", "kind": "dev", "target": null}"#;

    // Clean workspace: ruchy has only allowed dev-dep, ruchy-cot has 0 deps.
    let clean = format!(
        r#"{{"packages": [
            {{"name": "ruchy", "dependencies": [{dev}]}},
            {{"name": "ruchy-cot", "dependencies": []}}
        ]}}"#
    );
    assert!(declared_problems(&clean, allowed).is_empty());

    // Planted-crate negative tests on ruchy-cot (normal, dev, build).
    for (kind, label) in [
        ("null", "normal"),
        (r#""dev""#, "dev"),
        (r#""build""#, "build"),
    ] {
        let planted = format!(
            r#"{{"packages": [
                {{"name": "ruchy", "dependencies": [{dev}]}},
                {{"name": "ruchy-cot", "dependencies": [{{"name": "serde", "kind": {kind}}}]}}
            ]}}"#
        );
        assert_eq!(
            declared_problems(&planted, allowed),
            [format!("ruchy-cot must have 0 deps, found serde ({label})")]
        );
    }
}

#[test]
fn ruchy_lower_zero_dependency_negative_tests() {
    let allowed = "# paiml\naprender-fft\nruchy\nruchy-cot\nruchy-embed\nruchy-lower\n";
    let dev = r#"{"name": "aprender-fft", "kind": "dev", "target": null}"#;

    // Clean workspace: ruchy-lower has 0 deps.
    let clean = format!(
        r#"{{"packages": [
            {{"name": "ruchy", "dependencies": [{dev}]}},
            {{"name": "ruchy-lower", "dependencies": []}}
        ]}}"#
    );
    assert!(declared_problems(&clean, allowed).is_empty());

    // Planted-crate negative tests on ruchy-lower (normal, dev, build).
    for (kind, label) in [
        ("null", "normal"),
        (r#""dev""#, "dev"),
        (r#""build""#, "build"),
    ] {
        let planted = format!(
            r#"{{"packages": [
                {{"name": "ruchy", "dependencies": [{dev}]}},
                {{"name": "ruchy-lower", "dependencies": [{{"name": "serde", "kind": {kind}}}]}}
            ]}}"#
        );
        assert_eq!(
            declared_problems(&planted, allowed),
            [format!(
                "ruchy-lower must have 0 deps, found serde ({label})"
            )]
        );
    }
}

#[test]
fn ruchy_grammar_oracle_zero_dependency_negative_tests() {
    let allowed =
        "# paiml\naprender-fft\nruchy\nruchy-cot\nruchy-embed\nruchy-grammar-oracle\nruchy-lower\n";
    let dev = r#"{"name": "aprender-fft", "kind": "dev", "target": null}"#;

    let clean = format!(
        r#"{{"packages": [
            {{"name": "ruchy", "dependencies": [{dev}]}},
            {{"name": "ruchy-grammar-oracle", "dependencies": []}}
        ]}}"#
    );
    assert!(declared_problems(&clean, allowed).is_empty());

    for (kind, label) in [
        ("null", "normal"),
        (r#""dev""#, "dev"),
        (r#""build""#, "build"),
    ] {
        let planted = format!(
            r#"{{"packages": [
                {{"name": "ruchy", "dependencies": [{dev}]}},
                {{"name": "ruchy-grammar-oracle", "dependencies": [{{"name": "serde", "kind": {kind}}}]}}
            ]}}"#
        );
        assert_eq!(
            declared_problems(&planted, allowed),
            [format!(
                "ruchy-grammar-oracle must have 0 deps, found serde ({label})"
            )]
        );
    }
}
