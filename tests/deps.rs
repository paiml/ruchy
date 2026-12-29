//! PV-RUCHY-ML-001: Release-blocking Diet Jidoka Gate.
//!
//! Enforces:
//!   1. `Cargo.lock` resolves to EXACTLY 6 packages (`ruchy` + 5 dependency-free
//!      `paiml/aprender` leaf crates), with zero third-party crates (`allowlist.txt`).
//!   2. Every `src/**/*.rs` file is <= 2,000 LOC (matching `scripts/verify-loc-budget.sh`),
//!      anti-vacuity (`> 0` files), and total `src/` LOC stays strictly `< 72,000`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const LOCK: &str = include_str!("../Cargo.lock");
const ALLOWED: &str = include_str!("../allowlist.txt");
const MAX_FILE_LOC: usize = 2_000;
const MAX_TOTAL_SRC_LOC: usize = 72_000;
const EXPECTED_LOCK_PACKAGES: usize = 6;

fn resolved_packages(lock: &str) -> Vec<String> {
    let mut pkgs = Vec::new();
    let mut in_pkg = false;
    for line in lock.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            in_pkg = true;
            continue;
        }
        if t.starts_with('[') {
            in_pkg = false;
            continue;
        }
        if in_pkg {
            if let Some(rest) = t.strip_prefix("name = \"") {
                if let Some(name) = rest.strip_suffix('"') {
                    pkgs.push(name.to_string());
                }
            }
        }
    }
    pkgs
}

fn allowlist_set(allowed: &str) -> BTreeSet<String> {
    allowed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

fn problems(lock: &str, allowed: &str) -> Vec<String> {
    let allow = allowlist_set(allowed);
    let mut out = Vec::new();
    for pkg in resolved_packages(lock) {
        if !allow.contains(&pkg) {
            out.push(format!("not on the allowlist: {pkg}"));
        }
    }
    out
}

fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir).expect("read src dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn cargo_lock_has_only_allowlisted_packages() {
    let bad = problems(LOCK, ALLOWED);
    assert!(bad.is_empty(), "disallowed packages in Cargo.lock: {bad:?}");
}

#[test]
fn cargo_lock_has_exact_six_packages() {
    let pkgs = resolved_packages(LOCK);
    println!("Cargo.lock packages ({}): {pkgs:?}", pkgs.len());
    assert_eq!(
        pkgs.len(),
        EXPECTED_LOCK_PACKAGES,
        "PV-RUCHY-ML-001 VIOLATION: Cargo.lock must have exactly {EXPECTED_LOCK_PACKAGES} packages, found {}: {pkgs:?}",
        pkgs.len()
    );
}

#[test]
fn falsify_extra_third_party_crate_is_rejected() {
    let bad_lock = format!("{LOCK}\n[[package]]\nname = \"serde\"\nversion = \"1.0.0\"\n");
    assert_eq!(
        problems(&bad_lock, ALLOWED),
        vec!["not on the allowlist: serde"]
    );
}

#[test]
fn src_loc_budget_enforced() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    files.sort();
    assert!(!files.is_empty(), "anti-vacuity: 0 .rs files under src/");

    let mut total_loc = 0usize;
    let mut max_loc = 0usize;
    let mut max_file = String::new();
    let mut over_cap = Vec::new();

    for path in &files {
        let text = fs::read_to_string(path).expect("read .rs file");
        let lines = text.lines().count();
        total_loc += lines;
        if lines > max_loc {
            max_loc = lines;
            max_file = path.display().to_string();
        }
        if lines > MAX_FILE_LOC {
            over_cap.push(format!(
                "{}: {lines} LOC (> {MAX_FILE_LOC})",
                path.display()
            ));
        }
    }

    println!(
        "PV-RUCHY-ML-001 src/ LOC: total={total_loc} (< {MAX_TOTAL_SRC_LOC}), files={}, max_file={max_loc} ({max_file})",
        files.len()
    );
    assert!(
        over_cap.is_empty(),
        "PV-RUCHY-ML-001 VIOLATION: file(s) exceed {MAX_FILE_LOC} LOC: {over_cap:?}"
    );
    assert!(
        total_loc < MAX_TOTAL_SRC_LOC,
        "PV-RUCHY-ML-001 VIOLATION: total src/ LOC {total_loc} >= {MAX_TOTAL_SRC_LOC}"
    );
}
