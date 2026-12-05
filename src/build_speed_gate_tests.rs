//! Regression tests for build/test compilation speed invariants.
//!
//! Guards against regressions that force full crate recompilation on warm no-op
//! builds or duplicate compilation of dependency crates across `dev` and `test`
//! profiles.

fn profile_dep_debug(doc: &toml::Value, profile: &str) -> Option<bool> {
    doc.get("profile")?
        .get(profile)?
        .get("package")?
        .get("*")?
        .get("debug")?
        .as_bool()
}

#[test]
fn test_profile_test_deps_disable_debug_matching_dev() {
    let manifest_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest_path).expect("read Cargo.toml");
    let doc: toml::Value = toml::from_str(&text).expect("parse Cargo.toml");

    assert_eq!(
        profile_dep_debug(&doc, "dev"),
        Some(false),
        "profile.dev.package.\"*\" must keep debug = false"
    );
    assert_eq!(
        profile_dep_debug(&doc, "test"),
        Some(false),
        "profile.test.package.\"*\" must set debug = false to match dev and avoid recompiling all deps"
    );
}

#[test]
fn test_build_rs_avoids_wall_clock_timestamp_cache_bust() {
    let build_rs_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("build.rs");
    let src = std::fs::read_to_string(&build_rs_path).expect("read build.rs");
    assert!(
        !src.contains("SystemTime::now()"),
        "build.rs must not use SystemTime::now() for RUCHY_BUILD_TIMESTAMP (busts incremental cache and breaks reproducible builds)"
    );
}

#[test]
fn test_build_rs_does_not_unconditionally_watch_missing_binding_yaml() {
    let build_rs_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("build.rs");
    let src = std::fs::read_to_string(&build_rs_path).expect("read build.rs");
    assert!(
        !src.contains("println!(\"cargo:rerun-if-changed={}\", binding_path.display());\n\n    if !binding_path.exists()"),
        "build.rs emits rerun-if-changed on a missing binding.yaml path, forcing cargo to re-run build.rs on every warm build"
    );
}

#[allow(dead_code)]
mod build_rs {
    include!("../build.rs");

    #[test]
    fn test_resolve_build_timestamp_is_deterministic() {
        assert_eq!(resolve_build_timestamp(None), "0");
        assert_eq!(
            resolve_build_timestamp(Some("1700000000".to_string())),
            "1700000000"
        );
    }

    #[test]
    fn test_binding_watch_path_skips_missing_and_watches_existing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir
            .path()
            .join("provable-contracts/contracts/ruchy/binding.yaml");
        assert_eq!(binding_watch_path(&missing), None);

        let existing = dir.path().join("binding.yaml");
        std::fs::write(&existing, "version: \"1\"\nbindings: []\n").expect("write");
        assert_eq!(binding_watch_path(&existing), Some(existing.as_path()));
    }

    #[test]
    fn test_rhl_parser_is_fresh_tracks_file_presence() {
        let dir = tempfile::tempdir().expect("tempdir");
        let grammar = dir.path().join("grammar.lalrpop");
        let build_script = dir.path().join("build.rs");
        let generated = dir.path().join("grammar.rs");
        std::fs::write(&grammar, "grammar;").expect("write grammar");
        std::fs::write(&build_script, "fn main() {}").expect("write build.rs");
        assert!(!rhl_parser_is_fresh(&generated, &grammar, &build_script));

        std::fs::write(&generated, "// generated").expect("write generated");
        assert!(rhl_parser_is_fresh(&generated, &grammar, &build_script));
    }
}
