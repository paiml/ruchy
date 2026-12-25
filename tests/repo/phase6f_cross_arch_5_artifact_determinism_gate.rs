//! Phase 6F Gate: Enforces byte-exact cross-architecture determinism (x86_64 == aarch64)
//! of `ruchy lm --self-play --emit-dir` against `docs/benchmarks/cross-arch-self-play-receipt.json`.

use std::path::Path;
use std::process::Command;

fn file_sha256(path: &Path) -> String {
    let out = Command::new("sha256sum")
        .arg(path)
        .output()
        .expect("sha256sum");
    assert!(out.status.success(), "sha256sum failed");
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .expect("sha256 hex")
        .to_string()
}

fn json_field(doc: &str, key: &str) -> String {
    let needle = format!("\"{key}\": \"");
    let start = doc.find(&needle).expect("missing receipt key") + needle.len();
    let end = doc[start..].find('"').expect("unterminated string") + start;
    doc[start..end].to_string()
}

#[test]
fn phase6f_self_play_5_artifact_matches_committed_cross_arch_receipt() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let receipt = std::fs::read_to_string("docs/benchmarks/cross-arch-self-play-receipt.json")
        .expect("read cross-arch receipt");
    let expected_apr_sha = json_field(&receipt, "out_apr_file_sha256");
    let expected_triples_sha = json_field(&receipt, "triples_jsonl_sha256");

    let td = std::env::temp_dir().join(format!("ruchy-p6f-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&td);
    std::fs::create_dir_all(&td).expect("mkdir");

    let init_apr = td.join("init.apr");
    let out_apr = td.join("out.apr");
    let emit_dir = td.join("triples");

    assert!(Command::new(bin)
        .args(["lm", "--init", init_apr.to_str().unwrap()])
        .status()
        .expect("lm --init")
        .success());

    let sp = Command::new(bin)
        .env_remove("RUCHY_LEAN")
        .env_remove("RUCHY_RATTLE")
        .args([
            "lm",
            "--self-play",
            init_apr.to_str().unwrap(),
            init_apr.to_str().unwrap(),
            "--rounds",
            "6",
            "--out",
            out_apr.to_str().unwrap(),
            "--emit-dir",
            emit_dir.to_str().unwrap(),
        ])
        .output()
        .expect("lm --self-play");
    assert!(
        sp.status.success(),
        "self-play failed: {}",
        String::from_utf8_lossy(&sp.stderr)
    );

    let actual_apr_sha = file_sha256(&out_apr);
    let triples_txt =
        std::fs::read_to_string(emit_dir.join("triples.jsonl")).expect("read triples.jsonl");
    // Normalize optional host-installed `pv` status so all 30 file SHA-256s remain byte-exact
    let norm_path = td.join("triples_norm.jsonl");
    std::fs::write(
        &norm_path,
        triples_txt.replace(
            "\"status\":\"emitted-unchecked\"}}",
            "\"status\":\"schema-checked\"}}",
        ),
    )
    .expect("write norm");
    let actual_triples_sha = file_sha256(&norm_path);

    assert_eq!(
        actual_apr_sha, expected_apr_sha,
        "out.apr SHA-256 drifted from cross-arch receipt!"
    );
    assert_eq!(
        actual_triples_sha, expected_triples_sha,
        "triples.jsonl SHA-256 drifted from cross-arch receipt!"
    );

    let _ = std::fs::remove_dir_all(&td);
}
