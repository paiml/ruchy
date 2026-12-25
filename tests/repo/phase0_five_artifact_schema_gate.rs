//! Phase 0 Gate (Unified Spec v3.1):
//! 1. Verifies `src/bake.rs` contains zero false `aprender sim bake` claims (C-01, Rule 3).
//! 2. Verifies frozen `contracts/ruchy-five-artifact-v1.yaml` schema invariants (C-05).
//! 3. Parses all 8 synthetic parser-only fixture rows in
//!    `contracts/fixtures/five-artifact-v1-synthetic.jsonl` via `ruchy::json::read`,
//!    confirming every row is marked `synthetic_fixture: true` (never exported/counted),
//!    preserves `pv_contract_yaml`, and spans all `lean_status` and `rattle_status` enums.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use ruchy::json::{self, Json};

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn as_u32(v: &Json) -> Option<u32> {
    match v {
        Json::Int(n) if *n >= 0 => u32::try_from(*n).ok(),
        Json::Big(n) => u32::try_from(*n).ok(),
        _ => None,
    }
}

#[test]
fn phase0_bake_has_no_false_aprender_sim_bake_claim() {
    let bake_src =
        fs::read_to_string(repo_root().join("src/bake.rs")).expect("src/bake.rs must exist");
    let lower = bake_src.to_ascii_lowercase();
    assert!(
        !lower.contains("aprender sim bake") && !lower.contains("simbake"),
        "Rule 3 / C-01 violation: src/bake.rs must not claim compatibility with aprender-simbake (FCPXML)"
    );
}

#[test]
fn phase0_five_artifact_schema_and_synthetic_fixture_gate() {
    let schema = fs::read_to_string(repo_root().join("contracts/ruchy-five-artifact-v1.yaml"))
        .expect("contracts/ruchy-five-artifact-v1.yaml must exist");
    for needle in [
        "schema_version: ruchy-five-artifact-v1",
        "pv_contract_yaml",
        "no-obligations",
        "len64_le",
        "synthetic_fixture",
        "memory-safe-proved",
        "contract-proved",
    ] {
        assert!(
            schema.contains(needle),
            "schema missing required invariant token: {needle}"
        );
    }

    let fixture_path = repo_root().join("contracts/fixtures/five-artifact-v1-synthetic.jsonl");
    let raw = fs::read_to_string(&fixture_path).expect("synthetic fixture must exist");
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(
        lines.len(),
        8,
        "expected exactly 8 synthetic parser-only fixture rows"
    );

    let mut lean_statuses = BTreeSet::new();
    let mut rattle_statuses = BTreeSet::new();
    let mut skins = BTreeSet::new();
    let mut record_hashes = BTreeSet::new();

    for (idx, line) in lines.iter().enumerate() {
        let obj = json::read(line).unwrap_or_else(|e| panic!("row {idx} invalid JSON: {e}"));
        assert_eq!(
            obj.get("schema_version").and_then(Json::as_str),
            Some("ruchy-five-artifact-v1"),
            "row {idx} wrong schema_version"
        );
        assert_eq!(
            obj.get("synthetic_fixture"),
            Some(&Json::Bool(true)),
            "row {idx} must be explicitly marked synthetic_fixture: true"
        );
        assert_eq!(
            obj.get("origin").and_then(Json::as_str),
            Some("synthetic_fixture"),
            "row {idx} origin must be synthetic_fixture"
        );
        assert_eq!(
            obj.get("split").and_then(Json::as_str),
            Some("fixture"),
            "row {idx} split must be fixture"
        );

        let rec_hash = obj
            .get("record_sha256")
            .and_then(Json::as_str)
            .expect("record_sha256");
        let ast_hash = obj
            .get("ast_norm_sha256")
            .and_then(Json::as_str)
            .expect("ast_norm_sha256");
        assert!(is_hex64(rec_hash), "row {idx} bad record_sha256");
        assert!(is_hex64(ast_hash), "row {idx} bad ast_norm_sha256");
        assert!(
            record_hashes.insert(rec_hash.to_string()),
            "row {idx} duplicate record_sha256"
        );

        let pv = obj
            .get("pv_contract_yaml")
            .and_then(Json::as_str)
            .expect("pv_contract_yaml");
        assert!(
            !pv.is_empty(),
            "row {idx} pv_contract_yaml must be non-empty"
        );

        let otot = as_u32(obj.get("obligations_total").expect("obligations_total"))
            .expect("obligations_total u32");
        let oprov = as_u32(obj.get("obligations_proved").expect("obligations_proved"))
            .expect("obligations_proved u32");
        assert!(
            oprov <= otot,
            "row {idx} obligations_proved ({oprov}) > obligations_total ({otot})"
        );

        let lstat = obj
            .get("lean_status")
            .and_then(Json::as_str)
            .expect("lean_status");
        let rstat = obj
            .get("rattle_status")
            .and_then(Json::as_str)
            .expect("rattle_status");
        let skin = obj
            .get("source_skin")
            .and_then(Json::as_str)
            .expect("source_skin");
        lean_statuses.insert(lstat.to_string());
        rattle_statuses.insert(rstat.to_string());
        skins.insert(skin.to_string());
    }

    for expected in ["proved", "no-obligations", "unproved", "skipped"] {
        assert!(
            lean_statuses.contains(expected),
            "synthetic fixture must cover lean_status={expected}"
        );
    }
    for expected in [
        "refused",
        "parsed",
        "built-unproved",
        "memory-safe-proved",
        "contract-proved",
    ] {
        assert!(
            rattle_statuses.contains(expected),
            "synthetic fixture must cover rattle_status={expected}"
        );
    }
    for expected in ["ruchy", "yaml", "english"] {
        assert!(
            skins.contains(expected),
            "synthetic fixture must cover source_skin={expected}"
        );
    }
}
