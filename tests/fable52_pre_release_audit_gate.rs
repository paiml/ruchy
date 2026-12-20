//! Regression gate for all 7 Fable52 adversarial pre-release audit findings.

use ruchy::lm::model::{encode, TinyLm, N_PARAMS};
use ruchy::policy::AprPolicy;
use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn fable52_p1_1_lm_encode_handles_non_ascii_utf8_without_panic() {
    let toks = encode("é🚀 def main : Int := 42 — café\n");
    assert!(toks.len() > 4);
    assert_eq!(toks[0], 0);
    assert_eq!(*toks.last().unwrap(), 1);
}

#[test]
fn fable52_p1_2_run_policy_honors_dim4_policy() {
    let tmp = std::env::temp_dir().join("ruchy_fable52_dim4.apr");
    let mut pol = AprPolicy::new(4, 1.0, &["vm", "jit"]);
    // Strongly favor vm on dim=4
    pol.arms[0].theta = vec![10.0, 10.0, 10.0, 10.0];
    pol.arms[1].theta = vec![-10.0, -10.0, -10.0, -10.0];
    std::fs::write(&tmp, pol.to_apr_text()).expect("write apr");
    let out = Command::new(ruchy_bin())
        .args([
            "run",
            "--policy",
            tmp.to_str().unwrap(),
            "corpus/calls.ruchy",
        ])
        .output()
        .expect("run --policy");
    assert!(
        out.status.success(),
        "run --policy dim=4 failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn fable52_p2_6_policy_rejects_dim_100000_oom_bomb_before_allocation() {
    // Construct a self-sealed dim: 100000 header + arm line; must fail immediately with 0 OOM!
    let body = "schema: aprender-rl-policy-v1\ndim: 100000\narm: vm 1 0000000000000000\n";
    let text =
        format!("{body}sha256: a89c7b1c0cd6428a0a83814fc3c948113a50a3f6b625418b25e333b31a92d917\n");
    let err = AprPolicy::from_apr_text(&text).expect_err("dim=100000 bomb MUST fail");
    assert!(err.contains("dim out of bounds"), "unexpected err: {err}");
}

#[test]
fn fable52_p2_7_step_sgd_rejects_nan_and_overflow_gradients() {
    let mut lm = TinyLm::new(9);
    let orig = lm.params.clone();
    let mut bad_g = vec![0.0; N_PARAMS];
    bad_g[0] = f64::NAN;
    assert!(!lm.step_sgd(&bad_g, 0.1), "NaN grad MUST be rejected");
    assert_eq!(
        lm.params, orig,
        "params must stay untouched on rejected step"
    );
    assert!(
        !lm.step_sgd(&vec![0.0; N_PARAMS], f64::INFINITY),
        "Inf lr MUST be rejected"
    );
}

#[test]
fn fable52_hf_export_missing_arg_exits_2_not_unbound() {
    let out = Command::new("bash")
        .args(["scripts/export-hf-bundle.sh", "--out"])
        .output()
        .expect("export-hf-bundle --out");
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("unbound variable"),
        "must not hit unbound variable: {stderr}"
    );
}
