//! Phase 5.1 Gate: binary APR v2 CLI round-trip (`--export-v2` + auto-detect `load_lm`)
//! and deterministic `N=300` paired sealed-test scorecard (`--eval-scorecard`).

use std::process::Command;

#[test]
fn phase5_export_v2_cli_roundtrip_matches_legacy_completion() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let tmp = std::env::temp_dir().join(format!("ruchy-p5-v2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let legacy = tmp.join("m.apr");
    let v2 = tmp.join("m.v2.apr");

    let init = Command::new(bin)
        .args(["lm", "--init", legacy.to_str().unwrap(), "--seed", "77"])
        .output()
        .expect("init");
    assert!(init.status.success(), "init failed: {:?}", init);

    let exp = Command::new(bin)
        .args([
            "lm",
            "--export-v2",
            legacy.to_str().unwrap(),
            v2.to_str().unwrap(),
        ])
        .output()
        .expect("export-v2");
    assert!(
        exp.status.success(),
        "export-v2 failed: {}",
        String::from_utf8_lossy(&exp.stderr)
    );
    let raw = std::fs::read(&v2).expect("read v2");
    assert!(raw.starts_with(b"APR\0"), "expected binary APR\\0 v2 magic");

    let c_leg = Command::new(bin)
        .args([
            "lm",
            "--complete",
            legacy.to_str().unwrap(),
            "def f (x : Int) : Int := ",
        ])
        .output()
        .expect("complete legacy");
    let c_v2 = Command::new(bin)
        .args([
            "lm",
            "--complete",
            v2.to_str().unwrap(),
            "def f (x : Int) : Int := ",
        ])
        .output()
        .expect("complete v2");
    assert!(c_leg.status.success() && c_v2.status.success());
    assert_eq!(
        c_leg.stdout, c_v2.stdout,
        "binary APR\\0 v2 completion must match legacy hex bit-for-bit"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn phase5_eval_scorecard_is_deterministic_and_honestly_scored_by_mcnemar_verifier() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let tmp = std::env::temp_dir().join(format!("ruchy-p5-sc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let model = tmp.join("m.apr");
    let sc1 = tmp.join("scorecard1.json");
    let sc2 = tmp.join("scorecard2.json");

    let init = Command::new(bin)
        .args(["lm", "--init", model.to_str().unwrap(), "--seed", "42"])
        .output()
        .expect("init");
    assert!(init.status.success());

    for out in [&sc1, &sc2] {
        let ev = Command::new(bin)
            .args([
                "lm",
                "--eval-scorecard",
                model.to_str().unwrap(),
                out.to_str().unwrap(),
                "--seed",
                "12345",
            ])
            .output()
            .expect("eval-scorecard");
        assert!(
            ev.status.success(),
            "eval-scorecard failed: {}",
            String::from_utf8_lossy(&ev.stderr)
        );
    }

    let b1 = std::fs::read(&sc1).expect("read sc1");
    let b2 = std::fs::read(&sc2).expect("read sc2");
    assert_eq!(
        b1, b2,
        "N=300 sealed scorecard must be bit-for-bit deterministic"
    );
    let s1 = String::from_utf8(b1).expect("utf8");
    assert!(s1.contains("\"n_tasks\": 300"));
    assert!(s1.contains("\"k_hidden\": 8"));

    // Untrained 6.4K model must trigger honest PIVOT_TRIGGERED under FALSIFY-RUCHY-01
    let verify = Command::new(bin)
        .args([
            "run",
            "scripts/verify-self-play-scorecard.ruchy",
            "--",
            sc1.to_str().unwrap(),
        ])
        .output()
        .expect("verify-self-play-scorecard.ruchy");
    assert!(
        !verify.status.success(),
        "untrained model must NOT pass FALSIFY-RUCHY-01"
    );
    let stderr = String::from_utf8_lossy(&verify.stderr);
    assert!(
        stderr.contains("PIVOT_REQUIRED"),
        "expected honest PIVOT_REQUIRED from Paired McNemar verifier, got: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
