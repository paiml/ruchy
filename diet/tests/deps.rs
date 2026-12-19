//! R1: every package the build resolves is on the allowlist of paiml
//! crates, and comes from crates.io or from a paiml repository.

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
    let allowed: Vec<&str> = ALLOWED.lines().filter(|l| !l.starts_with('#')).collect();
    // Extract every `"packages":[...]` package `"name":"..."` field via
    // exact `"id":"..."` entries in `"resolve":{"nodes":[...]}`.
    let resolve = text.split("\"resolve\":").nth(1).expect("resolve section");
    let mut seen = 0usize;
    for chunk in resolve.split("\"id\":\"").skip(1) {
        let id = chunk.split('"').next().unwrap_or("");
        // Cargo metadata v1 id format: `registry+...#name@ver` or `path+...#name@ver`
        let tail = id.rsplit('#').next().unwrap_or(id);
        let name = tail.split('@').next().unwrap_or(tail);
        let name = name.split(' ').next().unwrap_or(name);
        assert!(
            allowed.contains(&name),
            "resolved package `{name}` (id `{id}`) is not on allowlist.txt"
        );
        seen += 1;
    }
    assert!(seen >= 6, "expected >= 6 resolved packages, got {seen}");
}
