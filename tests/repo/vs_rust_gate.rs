//! Phase 1B: `examples/vs_rust/` Distinct-Mechanism Corpus, Anti-Clone Similarity & Table Seal Gate.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

fn tokenize_norm(src: &str) -> BTreeSet<String> {
    src.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty() && !t.chars().all(|c| c.is_ascii_digit()))
        .map(|t| t.to_string())
        .collect()
}

fn jaccard(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    let inter = a.intersection(b).count() as f64;
    let uni = a.union(b).count() as f64;
    if uni == 0.0 {
        0.0
    } else {
        inter / uni
    }
}

#[test]
fn phase1b_vs_rust_manifest_anti_clone_and_direct_wasm_gate() {
    let manifest_txt =
        std::fs::read_to_string("examples/vs_rust/manifest.json").expect("read manifest.json");
    let root = ruchy::json::read(&manifest_txt).expect("parse manifest.json");
    let mut allowed = BTreeSet::new();
    if let Some(ruchy::json::Json::Array(arr)) = root.get("mechanisms_closed_taxonomy") {
        for item in arr {
            if let Some(s) = item.as_str() {
                allowed.insert(s.to_string());
            }
        }
    }
    assert!(!allowed.is_empty(), "taxonomy cannot be empty");

    let pairs = match root.get("pairs") {
        Some(ruchy::json::Json::Array(a)) => a,
        _ => panic!("manifest missing pairs array"),
    };
    assert!(pairs.len() >= 10, "expected >= 10 curated pairs");

    let mut mech_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut token_sets: Vec<(String, BTreeSet<String>)> = Vec::new();

    for p in pairs {
        let get_str = |k: &str| {
            p.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| panic!("missing string field {k}"))
                .to_string()
        };
        let id = get_str("id");
        let mech = get_str("mechanism");
        let tag = get_str("safety_tag");
        let r_file = get_str("ruchy_file");
        let wasm_direct = matches!(p.get("wasm_direct"), Some(ruchy::json::Json::Bool(true)));

        assert!(
            allowed.contains(&mech),
            "{id}: mechanism `{mech}` not in closed taxonomy"
        );
        assert!(
            tag == "PROVED-ELIDED" || tag == "CHECKED-FAULT",
            "{id}: invalid safety_tag `{tag}`"
        );
        let cnt = mech_counts.entry(mech.clone()).or_insert(0);
        *cnt += 1;
        assert!(*cnt <= 5, "mechanism `{mech}` exceeded max 5 variants");

        for k in ["naive_rs", "idiomatic_rs", "expert_rs"] {
            let p_rs = Path::new("examples/vs_rust").join(get_str(k));
            assert!(p_rs.exists(), "{id}: missing {}", p_rs.display());
        }

        let r_path = Path::new("examples/vs_rust").join(&r_file);
        let src = std::fs::read_to_string(&r_path).expect("read ruchy file");
        token_sets.push((id.clone(), tokenize_norm(&src)));

        let ast = if r_file.ends_with(".yaml") {
            ruchy::yaml::parse(&src).unwrap_or_else(|e| panic!("{id}: yaml parse: {e}"))
        } else {
            ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("{id}: parse: {e}"))
        };
        let typed = ruchy::check::check(&ast).unwrap_or_else(|e| panic!("{id}: check: {e}"));
        let module = ruchy::lower::lower(&typed);

        if wasm_direct {
            let wasm = ruchy::wasm::emit::emit_direct(&module, &[])
                .unwrap_or_else(|e| panic!("{id}: emit_direct: {e}"));
            assert!(
                wasm.len() < 4096,
                "{id}: Direct WASM {} bytes >= 4096",
                wasm.len()
            );
        }
    }

    // Fable52 token-normalized similarity anti-clone gate (< 0.85)
    for i in 0..token_sets.len() {
        for j in (i + 1)..token_sets.len() {
            let sim = jaccard(&token_sets[i].1, &token_sets[j].1);
            assert!(
                sim < 0.85,
                "near-duplicate detected: {} vs {} (Jaccard={sim:.3} >= 0.85)",
                token_sets[i].0,
                token_sets[j].0
            );
        }
    }

    // Verify SHA-256-sealed table integrity & distinct-mechanism count
    let v = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .args(["run", "scripts/verify-vs-rust.ruchy"])
        .output()
        .expect("verify-vs-rust.ruchy");
    assert!(
        v.status.success(),
        "verify-vs-rust.ruchy failed: stdout={} stderr={}",
        String::from_utf8_lossy(&v.stdout),
        String::from_utf8_lossy(&v.stderr)
    );
    let table = std::fs::read_to_string("docs/benchmarks/vs-rust-table.md").expect("read table");
    assert!(
        table.contains(&format!(
            "**Distinct Mechanisms Verified:** `{}`",
            mech_counts.len()
        )),
        "table distinct-mechanism count out of sync with manifest"
    );
}
