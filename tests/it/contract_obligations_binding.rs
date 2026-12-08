//! Validates that every `proof_obligations[*].applies_to` in
//! `contracts/**/*.{yaml,yml}` resolves to `"all"` or a key defined in that
//! contract's `equations` map (fail-closed on malformed structure or unknown targets).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn check_target(
    name: &str,
    idx: usize,
    target: &str,
    equations: &HashSet<&str>,
) -> Result<(), String> {
    if target != "all" && !equations.contains(target) {
        return Err(format!(
            "{name}: proof_obligations[{idx}].applies_to `{target}` not in equations {equations:?}"
        ));
    }
    Ok(())
}

fn parse_equations<'a>(
    name: &str,
    doc: &'a serde_yaml_ng::Value,
) -> Result<HashSet<&'a str>, String> {
    let Some(eq_val) = doc.get("equations") else {
        return Err(format!("{name}: missing `equations` mapping"));
    };
    let Some(map) = eq_val.as_mapping() else {
        return Err(format!("{name}: `equations` must be a mapping"));
    };
    let mut names = HashSet::new();
    for k in map.keys() {
        let Some(s) = k.as_str() else {
            return Err(format!("{name}: non-string key in `equations`: {k:?}"));
        };
        names.insert(s);
    }
    if names.is_empty() {
        return Err(format!("{name}: `equations` mapping is empty"));
    }
    Ok(names)
}

fn check_obligation_applies_to(
    name: &str,
    idx: usize,
    ob: &serde_yaml_ng::Value,
    equations: &HashSet<&str>,
) -> Result<(), String> {
    let Some(map) = ob.as_mapping() else {
        return Err(format!(
            "{name}: proof_obligations[{idx}] must be a mapping, got {ob:?}"
        ));
    };
    let Some(val) = map.get(serde_yaml_ng::Value::String("applies_to".to_string())) else {
        return Err(format!(
            "{name}: proof_obligations[{idx}] is missing required `applies_to` binding"
        ));
    };
    if let Some(target) = val.as_str() {
        return check_target(name, idx, target, equations);
    }
    let Some(seq) = val.as_sequence() else {
        return Err(format!(
            "{name}: proof_obligations[{idx}].applies_to must be string or string list, got {val:?}"
        ));
    };
    if seq.is_empty() {
        return Err(format!(
            "{name}: proof_obligations[{idx}].applies_to is empty sequence"
        ));
    }
    for item in seq {
        let Some(s) = item.as_str() else {
            return Err(format!(
                "{name}: proof_obligations[{idx}].applies_to contains non-string {item:?}"
            ));
        };
        check_target(name, idx, s, equations)?;
    }
    Ok(())
}

fn check_contract_applies_to(name: &str, yaml: &str) -> Result<usize, String> {
    let doc: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(yaml).map_err(|e| format!("{name}: YAML parse error: {e}"))?;
    // Every contract must carry the key: otherwise a misspelling skips the gate.
    let Some(ob_val) = doc.get("proof_obligations") else {
        return Err(format!("{name}: missing `proof_obligations`"));
    };
    let Some(obligations) = ob_val.as_sequence() else {
        return Err(format!("{name}: `proof_obligations` must be a sequence"));
    };
    if obligations.is_empty() {
        return Err(format!("{name}: `proof_obligations` must not be empty"));
    }
    let equations = parse_equations(name, &doc)?;
    for (idx, ob) in obligations.iter().enumerate() {
        check_obligation_applies_to(name, idx, ob, &equations)?;
    }
    Ok(obligations.len())
}

fn collect_yaml_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let ft = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if ft.is_symlink() {
            return Err(format!(
                "{}: symlink not allowed under contracts/",
                path.display()
            ));
        }
        if ft.is_dir() {
            collect_yaml_files_recursive(&path, out)?;
        } else if ft.is_file()
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("yaml" | "yml")
            )
        {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn all_contracts_applies_to_resolve_to_defined_equations() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
    let mut files = Vec::new();
    collect_yaml_files_recursive(&dir, &mut files)?;
    files.sort();
    let mut validated_obligations = 0usize;
    for path in &files {
        let name = path.display().to_string();
        let yaml = fs::read_to_string(path).map_err(|e| format!("{name}: {e}"))?;
        validated_obligations += check_contract_applies_to(&name, &yaml)?;
    }
    assert!(
        !files.is_empty() && validated_obligations > 0,
        "anti-vacuity: expected >= 1 contract YAML and >= 1 validated obligation under contracts/"
    );
    Ok(())
}

#[test]
fn applies_to_validator_accepts_valid_synthetic_contracts() {
    let valid_cases = [
        (
            "single-eq",
            "equations:\n  eq_a:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: eq_a\n",
            1usize,
        ),
        (
            "list-eq",
            "equations:\n  eq_a:\n    formula: x\n  eq_b:\n    formula: y\nproof_obligations:\n  - type: safety\n    applies_to: [eq_a, eq_b]\n",
            1usize,
        ),
        (
            "all-eq",
            "equations:\n  eq_a:\n    formula: x\nproof_obligations:\n  - type: completeness\n    applies_to: all\n",
            1usize,
        ),
    ];
    for (name, yaml, expected_count) in valid_cases {
        assert_eq!(
            check_contract_applies_to(name, yaml),
            Ok(expected_count),
            "{name}"
        );
    }
}

#[test]
fn applies_to_validator_rejects_malformed_and_unknown_targets_mutant_kill() {
    let cases = [
        ("no-obligations-key", "metadata:\n  version: 1.0.0\n"),
        (
            "misspelled-obligations-key",
            "equations:\n  eq_real:\n    formula: x\nproof_obligation:\n  - type: safety\n    applies_to: eq_typo\n",
        ),
        (
            "unknown-str",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: eq_typo\n",
        ),
        (
            "unknown-seq",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: [eq_typo]\n",
        ),
        (
            "empty-seq",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: []\n",
        ),
        (
            "missing-applies-to",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n",
        ),
        (
            "non-mapping-obligation-scalar",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - \"applies_to: eq_typo\"\n",
        ),
        (
            "non-mapping-obligation-null",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - null\n",
        ),
        (
            "non-mapping-obligation-seq",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - [eq_real]\n",
        ),
        (
            "empty-obligations-list",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations: []\n",
        ),
        (
            "null-target",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: null\n",
        ),
        (
            "int-target",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: 42\n",
        ),
        (
            "map-target",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: { k: v }\n",
        ),
        (
            "non-seq-obligations",
            "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  ob1:\n    applies_to: eq_typo\n",
        ),
        (
            "missing-equations-for-all",
            "proof_obligations:\n  - type: completeness\n    applies_to: all\n",
        ),
        (
            "non-string-equation-key",
            "equations:\n  123:\n    formula: x\nproof_obligations:\n  - type: completeness\n    applies_to: all\n",
        ),
    ];
    for (name, yaml) in cases {
        assert!(check_contract_applies_to(name, yaml).is_err(), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn collect_yaml_files_rejects_symlink_loop_fail_closed() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    std::os::unix::fs::symlink(tmp.path(), tmp.path().join("loop")).expect("symlink");
    let mut out = Vec::new();
    let err = collect_yaml_files_recursive(tmp.path(), &mut out)
        .expect_err("symlink loop must fail closed with Err");
    assert!(err.contains("symlink not allowed"), "err: {err}");
}

#[test]
fn collect_yaml_files_does_not_skip_the_pv_cache_dir() {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let hidden = tmp.path().join(".pv").join("hidden.yaml");
    fs::create_dir(tmp.path().join(".pv")).expect("mkdir");
    fs::write(&hidden, "metadata: {}\n").expect("write");
    let mut out = Vec::new();
    collect_yaml_files_recursive(tmp.path(), &mut out).expect("walk");
    assert_eq!(out, [hidden]);
}
