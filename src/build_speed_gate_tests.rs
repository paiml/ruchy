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
