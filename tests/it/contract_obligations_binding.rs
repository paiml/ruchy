//! Validates that every `proof_obligations[*].applies_to` in `contracts/*.yaml`
//! resolves to `"all"` or an actual key defined in that contract's `equations`.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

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
        let Some(target) = ob.get("applies_to").and_then(|v| v.as_str()) else {
            continue;
        };
        if target != "all" && !equations.contains(target) {
            return Err(format!(
                "{name}: proof_obligations[{idx}].applies_to `{target}` not in equations {equations:?}"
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
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        let yaml = fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        check_contract_applies_to(name, &yaml)?;
        count += 1;
    }
    assert!(count >= 47, "expected >= 47 contract YAMLs, found {count}");
    Ok(())
}

#[test]
fn applies_to_validator_rejects_unknown_equation_mutant_kill() {
    let bad = "equations:\n  eq_real:\n    formula: x\nproof_obligations:\n  - type: safety\n    property: p\n    applies_to: eq_typo\n";
    assert!(check_contract_applies_to("bad.yaml", bad).is_err());
}
