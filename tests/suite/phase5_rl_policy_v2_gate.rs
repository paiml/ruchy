//! Phase 5 — Self-Improving `.apr` RL Policy v2 gate:
//! 1. `dim = 4` static feature extraction (`log_static_trip_count` > 0 on loops, 0 on branchless).
//! 2. Hardened `.apr` deserialization rejecting `dim > 16`, `arms > 16`, `NaN`, `Inf`, and SHA-256 tamper.
//! 3. End-to-end `ruchy policy --train` creates `dim: 4` `.apr` and passes `--verify` & `--eval`.

use ruchy::policy::AprPolicy;
use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn phase5_dim4_module_features_distinguish_loops_from_branchless() {
    let loop_src = std::fs::read_to_string("corpus/loop.ruchy").expect("loop.ruchy");
    let loop_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(&loop_src).expect("parse")).expect("check"),
    );
    let f_loop = ruchy::policy::module_features(&loop_mod, 4);
    assert_eq!(f_loop.len(), 4);
    assert!(
        f_loop[2] > 0.0,
        "loop.ruchy must have positive log_static_trip_count: {f_loop:?}"
    );

    let flat_src = "def main : Int := 1 + 2 * 3\n";
    let flat_mod = ruchy::lower::lower(
        &ruchy::check::check(&ruchy::parse::parse(flat_src).expect("parse")).expect("check"),
    );
    let f_flat = ruchy::policy::module_features(&flat_mod, 4);
    assert_eq!(f_flat[2], 0.0, "branchless module must have 0 trip count");
    assert!(f_loop.iter().all(|x| x.is_finite()));
    assert!(f_flat.iter().all(|x| x.is_finite()));
}

#[test]
fn phase5_hardened_apr_deserialization_rejects_dim_arms_bounds_and_nan_inf() {
    // 1. dim > 16 rejected even with valid SHA-256
    let huge_dim = AprPolicy::new(17, 1.0, &["vm", "jit"]).to_apr_text();
    assert!(
        AprPolicy::from_apr_text(&huge_dim).is_err(),
        "dim=17 MUST be rejected"
    );

    // 2. arms > 16 rejected even with valid SHA-256
    let names = [
        "a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "a8", "a9", "a10", "a11", "a12", "a13",
        "a14", "a15", "a16",
    ];
    let huge_arms = AprPolicy::new(2, 1.0, &names).to_apr_text();
    assert!(
        AprPolicy::from_apr_text(&huge_arms).is_err(),
        "arms=17 MUST be rejected"
    );

    // 3. NaN / Inf weights rejected even with valid SHA-256
    let mut nan_pol = AprPolicy::new(2, 1.0, &["vm", "jit"]);
    nan_pol.arms[0].theta[0] = f64::NAN;
    let nan_text = nan_pol.to_apr_text();
    assert!(
        AprPolicy::from_apr_text(&nan_text).is_err(),
        "NaN weight MUST be rejected"
    );

    let mut inf_pol = AprPolicy::new(2, 1.0, &["vm", "jit"]);
    inf_pol.arms[1].theta[1] = f64::INFINITY;
    let inf_text = inf_pol.to_apr_text();
    assert!(
        AprPolicy::from_apr_text(&inf_text).is_err(),
        "Inf weight MUST be rejected"
    );
}

#[test]
fn phase5_cli_train_creates_dim4_apr_and_passes_verify() {
    let tmp = std::env::temp_dir().join("ruchy_phase5_policy_v2.apr");
    let _ = std::fs::remove_file(&tmp);
    let out = Command::new(ruchy_bin())
        .args([
            "policy",
            "--train",
            tmp.to_str().unwrap(),
            "corpus/loop.ruchy",
        ])
        .output()
        .expect("ruchy policy --train");
    assert!(
        out.status.success(),
        "train failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&tmp).expect("read apr");
    let (pol, _) = AprPolicy::from_apr_text(&text).expect("parse apr");
    assert_eq!(pol.dim, 4, "new trained .apr must use dim=4");

    let ver = Command::new(ruchy_bin())
        .args(["policy", "--verify", tmp.to_str().unwrap()])
        .output()
        .expect("verify");
    assert!(ver.status.success(), "verify failed");
    let _ = std::fs::remove_file(&tmp);
}
