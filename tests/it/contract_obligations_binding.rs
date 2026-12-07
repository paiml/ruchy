//! Validates that every declared `proof_obligations[*].applies_to` in
//! `contracts/*.{yaml,yml}` resolves to `"all"` or a key defined in that
//! contract's `equations` map (fail-closed on non-string / unknown targets).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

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

fn check_contract_applies_to(name: &str, yaml: &str) -> Result<(), String> {
    let doc: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(yaml).map_err(|e| format!("{name}: YAML parse error: {e}"))?;
    let equations: HashSet<&str> = doc
        .get("equations")
        .and_then(|v| v.as_mapping())
        .map(|m| m.keys().filter_map(|k| k.as_str()).collect())
        .unwrap_or_default();
    let Some(obligations) = doc.get("proof_obligations").and_then(|v| v.as_sequence()) else {
        return Ok(());
    };
    for (idx, ob) in obligations.iter().enumerate() {
        let Some(val) = ob.get("applies_to") else {
            continue;
        };
        if let Some(target) = val.as_str() {
            check_target(name, idx, target, &equations)?;
        } else if let Some(seq) = val.as_sequence() {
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
                check_target(name, idx, s, &equations)?;
            }
        } else {
            return Err(format!(
                "{name}: proof_obligations[{idx}].applies_to must be string or string list, got {val:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn all_contracts_applies_to_resolve_to_defined_equations() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
    let mut count = 0usize;
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("yaml" | "yml")
        ) {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        let yaml = fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        check_contract_applies_to(name, &yaml)?;
        count += 1;
    }
    assert!(
        count > 0,
        "anti-vacuity: expected >= 1 contract YAML in contracts/"
    );
    Ok(())
}

#[test]
fn applies_to_validator_rejects_unknown_and_non_string_targets_mutant_kill() {
    let cases = [
        ("unknown-str", "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: eq_typo\n"),
        ("unknown-seq", "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: [eq_typo]\n"),
        ("empty-seq", "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: []\n"),
        ("null-target", "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: null\n"),
        ("int-target", "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: 42\n"),
        ("map-target", "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    applies_to: { k: v }\n"),
    ];
    for (name, yaml) in cases {
        assert!(check_contract_applies_to(name, yaml).is_err(), "{name}");
    }
}
