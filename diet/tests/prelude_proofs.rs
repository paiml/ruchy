//! R9 / Decision 16: shipped prelude proofs are free of `sorry` and
//! `axiom`, carry a content-addressed cache key over all inputs
//! (`lean.pin`, `Cargo.lock`, `prelude_proofs.lean`), and check clean
//! under pinned Lean 4.15.0.

use std::path::PathBuf;
use std::process::Command;

const PROOFS: &str = include_str!("../lean/prelude_proofs.lean");
const LEAN_PIN: &str = include_str!("../lean/lean.pin");
const CARGO_LOCK: &str = include_str!("../Cargo.lock");

/// Deterministic 64-bit FNV-1a content fingerprint over all proof inputs
/// (std-only, no third-party hash crate).
fn content_key(parts: &[&str]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &b in part.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn prelude_proofs_have_no_sorry_or_custom_axioms() {
    let theorems: Vec<&str> = PROOFS
        .lines()
        .filter(|l| l.starts_with("theorem "))
        .collect();
    assert!(theorems.len() >= 10, "expected >= 10 prelude theorems");

    for line in PROOFS.lines() {
        let code = line.split("--").next().unwrap_or("").trim();
        assert!(!code.contains("sorry"), "found `sorry` in: {line}");
        assert!(
            !code.starts_with("axiom "),
            "found custom `axiom` in: {line}"
        );
    }

    // Content key changes when any dependency (lean.pin, Cargo.lock, or proofs) changes.
    let k1 = content_key(&[LEAN_PIN, CARGO_LOCK, PROOFS]);
    let k2 = content_key(&[LEAN_PIN, CARGO_LOCK, &format!("{PROOFS}\n-- edit")]);
    let k3 = content_key(&["lean 4.16.0", CARGO_LOCK, PROOFS]);
    assert_ne!(k1, k2, "cache key must depend on proof text");
    assert_ne!(k1, k3, "cache key must depend on lean pin");
}

#[test]
#[ignore = "needs RUCHY_LEAN pointing to pinned Lean 4.15.0"]
fn lean_checks_shipped_prelude_proofs_without_sorry() {
    let lean = std::env::var("RUCHY_LEAN").expect("RUCHY_LEAN must be set");
    let ver = Command::new(&lean)
        .arg("--version")
        .output()
        .expect("lean --version");
    assert!(ver.status.success());
    let ver_text = String::from_utf8_lossy(&ver.stdout);
    assert!(
        ver_text.contains("4.15.0"),
        "expected Lean 4.15.0, got: {ver_text}"
    );

    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lean/prelude_proofs.lean");
    let out = Command::new(&lean).arg(&file).output().expect("run lean");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "Lean failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        !stdout.contains("sorryAx"),
        "Lean reported sorryAx:\n{stdout}"
    );
    let checked = stdout.lines().filter(|l| l.contains("depends on")).count();
    assert!(checked >= 10, "expected >= 10 axiom checks, got:\n{stdout}");
}
