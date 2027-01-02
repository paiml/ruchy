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

fn collect_files_with_ext(dir: &Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir).expect("read dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        let meta = fs::symlink_metadata(&path).expect("symlink_metadata");
        assert!(
            !meta.file_type().is_symlink(),
            "PV-RUCHY-ML-001 VIOLATION: symlink forbidden in compliance-checked tree: {}",
            path.display()
        );
        if meta.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') {
                continue;
            }
            collect_files_with_ext(&path, ext, out);
        } else if meta.is_file() && path.extension().and_then(|e| e.to_str()) == Some(ext) {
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
    let unique: BTreeSet<&str> = pkgs.iter().map(String::as_str).collect();
    println!("Cargo.lock packages ({}): {pkgs:?}", pkgs.len());
    assert_eq!(
        pkgs.len(),
        EXPECTED_LOCK_PACKAGES,
        "PV-RUCHY-ML-001 VIOLATION: Cargo.lock must have exactly {EXPECTED_LOCK_PACKAGES} packages, found {}: {pkgs:?}",
        pkgs.len()
    );
    assert_eq!(
        unique.len(),
        EXPECTED_LOCK_PACKAGES,
        "PV-RUCHY-ML-001 VIOLATION: Cargo.lock must have {EXPECTED_LOCK_PACKAGES} unique package names, found {}: {unique:?}",
        unique.len()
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
    collect_files_with_ext(&src_dir, "rs", &mut files);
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

const FORBIDDEN_LEAN_TOKENS: &[&str] = &["sorry", "sorryAx", "admit", "axiom", "Mathlib"];

fn check_clean_lean_text(text: &str) -> Result<(), (usize, &'static str)> {
    for (idx, line) in text.lines().enumerate() {
        for token in line.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if let Some(&bad) = FORBIDDEN_LEAN_TOKENS.iter().find(|&&f| f == token) {
                return Err((idx + 1, bad));
            }
        }
    }
    Ok(())
}

fn assert_clean_lean_file(path: &Path) {
    let raw_text = fs::read_to_string(path).expect("read .lean file");
    if let Err((line, tok)) = check_clean_lean_text(&raw_text) {
        panic!("forbidden Lean token `{tok}` in {}:{line}", path.display());
    }
}

fn check_lakefile_toml_zero_dep(lakefile: &str) -> Result<(), String> {
    for (idx, raw) in lakefile.lines().enumerate() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        let inspected = match raw.find('#') {
            Some(hash_pos) if !raw[..hash_pos].contains(['"', '\'']) => &raw[..hash_pos],
            _ => raw,
        };
        if inspected.contains('\\') {
            return Err(format!(
                "forbidden backslash escape in lakefile.toml:{}",
                idx + 1
            ));
        }
        let lower = inspected.to_ascii_lowercase();
        if lower.contains("require") || lower.contains("mathlib") {
            return Err(format!(
                "forbidden dependency/Mathlib entry in lakefile.toml:{}",
                idx + 1
            ));
        }
    }
    Ok(())
}

fn assert_zero_dep_lakefile(root: &Path) {
    assert!(
        !root.join("lakefile.lean").exists(),
        "contracts/lean/RuchyML/lakefile.lean is forbidden; use zero-dep lakefile.toml"
    );
    let lakefile = fs::read_to_string(root.join("lakefile.toml")).expect("read lakefile.toml");
    check_lakefile_toml_zero_dep(&lakefile).expect("lakefile.toml zero-dep check");
}

#[test]
fn ruchy_ml_lean_contracts_have_zero_sorry_and_zero_mathlib() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts/lean/RuchyML");
    assert_zero_dep_lakefile(&root);

    // Self-tests: raw-text token scan catches every forbidden token regardless of framing
    for bad in [
        "theorem bad : False := by sorry\n",
        "def «sorry» : Nat := 0\n",
        "def x := sorryAx\n",
        "theorem bad : False := by admit\n",
        "axiom bogus : False\n",
        "import Mathlib.Data.Nat.Basic\n",
        "def s := r##\"\"##; theorem bad : False := by sorry\n",
    ] {
        assert!(check_clean_lean_text(bad).is_err(), "must reject: {bad}");
    }
    assert!(check_clean_lean_text("#print axioms Ruchy.ML.PV001.checkDiet_iff\n").is_ok());
    assert!(check_lakefile_toml_zero_dep("[[\"\\u0072equire\"]]\n").is_err());
    assert!(check_lakefile_toml_zero_dep("name = \"#\" # require\n").is_err());

    let mut lean_files = Vec::new();
    collect_files_with_ext(&root, "lean", &mut lean_files);
    lean_files.sort();
    assert!(
        lean_files.len() >= 4,
        "anti-vacuity: expected >= 4 .lean files under contracts/lean/RuchyML/, found {}",
        lean_files.len()
    );

    for path in &lean_files {
        assert_clean_lean_file(path);
    }
}
