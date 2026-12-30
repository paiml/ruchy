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

fn skip_string_literal(bytes: &[u8], start: usize, out: &mut Vec<u8>) -> usize {
    out.push(bytes[start]);
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        out.push(b);
        i += 1;
        if b == b'\\' && i < bytes.len() {
            out.push(bytes[i]);
            i += 1;
        } else if b == b'"' {
            break;
        }
    }
    i
}

fn try_skip_char_literal(bytes: &[u8], start: usize, out: &mut Vec<u8>) -> Option<usize> {
    let mut i = start + 1;
    if i >= bytes.len() || bytes[i] == b'\n' || bytes[i] == b'\'' {
        return None;
    }
    if bytes[i] == b'\\' {
        i += 2;
        while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\'' && i - start <= 10 {
            i += 1;
        }
    } else {
        let ch = std::str::from_utf8(&bytes[i..]).ok()?.chars().next()?;
        i += ch.len_utf8();
    }
    if bytes.get(i) == Some(&b'\'') {
        out.extend_from_slice(&bytes[start..=i]);
        Some(i + 1)
    } else {
        None
    }
}

fn skip_guillemet(bytes: &[u8], start: usize, out: &mut Vec<u8>) -> usize {
    out.extend_from_slice(&bytes[start..start + 2]);
    let mut i = start + 2;
    while i < bytes.len() {
        if bytes.get(i..i + 2) == Some("»".as_bytes()) {
            out.extend_from_slice("»".as_bytes());
            return i + 2;
        }
        out.push(bytes[i]);
        i += 1;
    }
    i
}

fn skip_line_comment(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn is_lean_char_start(bytes: &[u8], i: usize) -> bool {
    if i == 0 {
        return true;
    }
    let prev = bytes[i - 1];
    prev.is_ascii() && !(prev.is_ascii_alphanumeric() || matches!(prev, b'_' | b'\'' | b'!' | b'?'))
}

fn assert_no_raw_or_interp_string(bytes: &[u8], i: usize) {
    let tail = &bytes[i..];
    assert!(
        !(tail.starts_with(b"r#\"") || tail.starts_with(b"s!\"") || tail.starts_with(b"m!\"")),
        "forbidden raw/interpolated Lean string literal in RuchyML contracts"
    );
}

fn strip_lean_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut depth = 0usize;
    while i < bytes.len() {
        if depth == 0 {
            assert_no_raw_or_interp_string(bytes, i);
        }
        match (depth, bytes[i], bytes.get(i..i + 2)) {
            (0, b'"', _) => i = skip_string_literal(bytes, i, &mut out),
            (0, b'\'', _) if is_lean_char_start(bytes, i) => {
                if let Some(next) = try_skip_char_literal(bytes, i, &mut out) {
                    i = next;
                } else {
                    out.push(b'\'');
                    i += 1;
                }
            }
            (0, _, Some(pair)) if pair == "«".as_bytes() => i = skip_guillemet(bytes, i, &mut out),
            (_, _, Some(b"/-")) => {
                depth += 1;
                i += 2;
            }
            (d, _, Some(b"-/")) if d > 0 => {
                depth -= 1;
                i += 2;
            }
            (0, _, Some(b"--")) => i = skip_line_comment(bytes, i),
            (0, b, _) | (_, b @ b'\n', _) => {
                out.push(b);
                i += 1;
            }
            _ => i += 1,
        }
    }
    assert_eq!(depth, 0, "unterminated Lean block comment or lexer desync");
    String::from_utf8(out).expect("valid utf-8 after comment strip")
}

fn assert_clean_lean_file(path: &Path) {
    let raw_text = fs::read_to_string(path).expect("read .lean file");
    let stripped = strip_lean_comments(&raw_text);
    for (idx, line) in stripped.lines().enumerate() {
        let tokens: Vec<&str> = line
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|t| !t.is_empty())
            .collect();
        for forbidden in ["sorry", "sorryAx", "admit", "axiom"] {
            assert!(
                !tokens.contains(&forbidden),
                "forbidden proof/axiom token `{forbidden}` in {}:{}",
                path.display(),
                idx + 1
            );
        }
        assert!(
            !tokens.contains(&"Mathlib"),
            "forbidden Mathlib reference in {}:{}",
            path.display(),
            idx + 1
        );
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

    // Self-tests: string literal, char literal quote-flip, guillemet, and identifier primes
    for trick in [
        "def s := \"/-\"\ntheorem bad : False := by sorry\n",
        "def q : Char := '\"'\ndef s := \" /- \"\ntheorem bad : False := by sorry\n",
        "def «/-» : Nat := 0\ntheorem bad : False := by sorry\n",
        "def x'' := 1\ndef s := \" /- \"\ntheorem bad : False := by sorry\n",
        "def α' := 1\ndef s := \" /- \"\ntheorem bad : False := by sorry\n",
    ] {
        assert!(strip_lean_comments(trick).contains("sorry"));
    }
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
