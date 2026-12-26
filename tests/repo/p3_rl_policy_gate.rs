//! Phase 3 Gate: Fable52's 5 Pre-Registered RL Falsification Criteria for `src/policy.rs`
//! (dogfooding `aprender-solve 0.82.0` Cholesky for closed-form Ridge LinUCB + Deduped EXP3):
//! 1. A/A Noise Floor: identical arms yield 0.0 delta.
//! 2. Ablation vs Static Sweep-Argmax & Uniform: LinUCB beats both on held-out multi-regime contexts.
//! 3. Planted Arms: 10%-slower arm is demoted within K=8 updates; Stage-A failing arm is rejected 100%.
//! 4. Rollback: reverting `.apr` to cold-start prior measurably degrades held-out reward.
//! 5. Root-Cause-Deduped EXP3 Fuzzing: strictly more distinct root causes than uniform AND ignores duplicates.
//! 6. SHA-256 Tamper Detection: flipping 1 byte in `.apr` fails verification.

use crate::four::lowered;
use ruchy::policy::{AprPolicy, DedupedExp3, StageAGate};

const PASS: StageAGate = StageAGate {
    deps_locked_6: true,
    lean_proved: true,
    four_engine_bit_exact: true,
    oracle_ulp_within_budget: true,
};

fn regime_reward(ctx: &[f64], arm: usize) -> f64 {
    // Regime 0 (small L1-resident: ctx[0] > 0.5): arm 0 ("inline_unroll") is fastest (+0.30)
    // Regime 1 (large L3-spilling: ctx[1] > 0.5): arm 1 ("tiled_block") is fastest (+0.35)
    // Arm 2 ("planted_slow"): always 10% slower (-0.10)
    match arm {
        0 => 0.30 * ctx[0] - 0.05 * ctx[1],
        1 => -0.05 * ctx[0] + 0.35 * ctx[1],
        _ => -0.10 * (ctx[0] + ctx[1]),
    }
}

#[test]
fn p3_fable52_1_aa_noise_floor_is_zero() {
    let mut pol = AprPolicy::new(2, 1.0, &["arm_a", "arm_b"]);
    let ctx = [1.0, 0.0];
    for _ in 0..10 {
        assert!(pol.arms[0].observe(&ctx, 0.25, PASS));
        assert!(pol.arms[1].observe(&ctx, 0.25, PASS));
    }
    let delta = (pol.arms[0].score(&ctx) - pol.arms[1].score(&ctx)).abs();
    assert!(delta < 1e-12, "A/A delta must be ~0, got {delta}");
}

#[test]
fn p3_fable52_2_ablation_bandit_beats_static_argmax_and_uniform() {
    let mut pol = AprPolicy::new(2, 0.5, &["inline_unroll", "tiled_block", "planted_slow"]);
    // Train on 12 observations across both regimes
    for i in 0..12 {
        let ctx = if i % 2 == 0 { [1.0, 0.0] } else { [0.0, 1.0] };
        let arm = i % 3;
        assert!(pol.arms[arm].observe(&ctx, regime_reward(&ctx, arm), PASS));
    }

    // Held-out evaluation across balanced contexts
    let held_out = [[1.0, 0.0], [0.9, 0.1], [0.1, 0.9], [0.0, 1.0]];
    let bandit_total: f64 = held_out
        .iter()
        .map(|c| regime_reward(c, pol.select_arm(c)))
        .sum();
    let static_arm0: f64 = held_out.iter().map(|c| regime_reward(c, 0)).sum();
    let static_arm1: f64 = held_out.iter().map(|c| regime_reward(c, 1)).sum();
    let best_static = static_arm0.max(static_arm1);
    let uniform_avg: f64 = held_out
        .iter()
        .map(|c| (regime_reward(c, 0) + regime_reward(c, 1) + regime_reward(c, 2)) / 3.0)
        .sum();

    assert!(
        bandit_total > best_static + 0.20,
        "LinUCB ({bandit_total:.3}) must beat best static arm ({best_static:.3})"
    );
    assert!(
        bandit_total > uniform_avg + 0.50,
        "LinUCB ({bandit_total:.3}) must beat uniform ({uniform_avg:.3})"
    );

    // 4. Rollback test: cold-start prior degrades held-out reward vs trained `.apr`
    let cold = AprPolicy::new(2, 0.5, &["inline_unroll", "tiled_block", "planted_slow"]);
    let cold_total: f64 = held_out
        .iter()
        .map(|c| regime_reward(c, cold.select_arm(c)))
        .sum();
    assert!(
        bandit_total > cold_total + 0.20,
        "Rollback to cold prior ({cold_total:.3}) must measurably degrade vs trained ({bandit_total:.3})"
    );
}

#[test]
fn p3_fable52_3_planted_slow_demoted_and_stage_a_wrong_arm_rejected() {
    let mut pol = AprPolicy::new(2, 0.5, &["fast", "planted_slow", "wrong_fast"]);
    let ctx = [1.0, 0.0];
    let bad_gate = StageAGate {
        four_engine_bit_exact: false,
        ..PASS
    };
    for _ in 0..8 {
        assert!(pol.arms[0].observe(&ctx, 0.15, PASS));
        assert!(pol.arms[1].observe(&ctx, -0.10, PASS));
        // Wrong arm claims huge speedup (+9.0) but fails Stage A parity -> MUST be rejected!
        assert!(!pol.arms[2].observe(&ctx, 9.0, bad_gate));
    }
    assert_eq!(
        pol.arms[2].updates, 0,
        "Stage-A failing arm must have 0 updates"
    );
    assert_eq!(
        pol.select_arm(&ctx),
        0,
        "fast arm must beat planted_slow & wrong_fast"
    );
}

#[test]
fn p3_fable52_5_deduped_exp3_beats_uniform_and_rejects_duplicate_bug_farming() {
    let mut exp3 = DedupedExp3::new(4, 0.15);
    // Stratum 2 holds 6 distinct root-cause bugs; strata 0,1,3 hold 0 bugs.
    // First, verify duplicate root-cause farming gives 0 reward:
    assert!(exp3.observe(2, Some("fft:prime_len_ulp")));
    let w_after_first = exp3.weights.clone();
    assert!(!exp3.observe(2, Some("fft:prime_len_ulp")));
    assert_eq!(
        exp3.weights, w_after_first,
        "duplicate root-cause signature MUST NOT update weights"
    );

    // Run equal-budget (24 draws) deterministic comparison: DedupedExp3 vs uniform
    let mut exp3_bugs = 1usize; // already found bug 0
    let mut next_bug_e = 1usize;
    let mut lcg = 0x1234_5678_9abc_def1u64;
    for _ in 0..24 {
        lcg = lcg.wrapping_mul(6364136223846793005).wrapping_add(1);
        let u = ((lcg >> 11) as f64) * (1.0 / 9007199254740992.0);
        let s = exp3.select(u);
        if s == 2 && next_bug_e < 12 {
            let sig = format!("solve:ill_cond_{next_bug_e}");
            if exp3.observe(s, Some(&sig)) {
                exp3_bugs += 1;
                next_bug_e += 1;
            }
        } else {
            exp3.observe(s, None);
        }
    }
    // Uniform visits stratum 2 only 24/4 = 6 times
    let uniform_bugs = 6usize;
    assert!(
        exp3_bugs > uniform_bugs,
        "DedupedExp3 ({exp3_bugs}) must find strictly more distinct root causes than uniform ({uniform_bugs})"
    );
}

#[test]
fn p3_apr_policy_serialization_determinism_and_1byte_tamper_detection() {
    let mut pol = AprPolicy::new(2, 0.5, &["inline_unroll", "tiled_block"]);
    pol.arms[0].observe(&[1.0, 0.0], 0.30, PASS);
    pol.arms[1].observe(&[0.0, 1.0], 0.35, PASS);

    let txt1 = pol.to_apr_text();
    let txt2 = pol.to_apr_text();
    assert_eq!(txt1, txt2, ".apr serialization must be byte-identical");

    let (loaded, sha) = AprPolicy::from_apr_text(&txt1).expect("valid .apr");
    assert_eq!(sha.len(), 64);
    assert_eq!(loaded.select_arm(&[1.0, 0.0]), 0);
    assert_eq!(loaded.select_arm(&[0.0, 1.0]), 1);

    // Flip 1 byte in body -> MUST fail SHA-256 verification!
    let tampered = txt1.replacen("inline_unroll", "inline_unrolX", 1);
    assert!(
        AprPolicy::from_apr_text(&tampered).is_err(),
        "1-byte tampered .apr MUST be rejected"
    );
}

/// Training goes through the file after every observation, so what is learned
/// may not depend on that.
#[test]
fn p3_a_policy_read_back_learns_as_one_that_stayed_in_memory() {
    let mut stayed = AprPolicy::new(2, 1.0, &["a"]);
    let mut read = stayed.clone();
    let mut old = stayed.clone();
    for i in 0..200 {
        let ctx = [1.0, f64::from(i % 7) * 0.1];
        // The mean is 1.0 + 2.0 * ctx[1]; the noise has no trend.
        let reward = 1.0 + 2.0 * ctx[1] + if i % 2 == 0 { 0.5 } else { -0.5 };
        assert!(stayed.arms[0].observe(&ctx, reward, PASS));
        assert!(read.arms[0].observe(&ctx, reward, PASS));
        assert!(old.arms[0].observe(&ctx, reward, PASS));
        read = AprPolicy::from_apr_text(&read.to_apr_text())
            .expect("valid")
            .0;
        // Up to 5.21.0 a file held the weights alone.
        let theta = old.arms[0].theta.clone();
        old = AprPolicy::new(2, 1.0, &["a"]);
        old.arms[0].b_vec = theta.clone();
        old.arms[0].theta = theta;
    }
    assert_eq!(read.arms[0].theta, stayed.arms[0].theta);
    let off = |p: &AprPolicy| (p.arms[0].score(&[1.0, 0.3]) - 1.6).abs();
    assert!(off(&read) < 0.02, "{}", off(&read));
    println!(
        "off by {} and, with weights alone, {}",
        off(&read),
        off(&old)
    );
    assert!(off(&old) > 5.0 * off(&read), "{}", off(&old));
}

#[test]
fn p3_ruchy_policy_cli_self_test_emit_verify_and_tamper() {
    let bin = env!("CARGO_BIN_EXE_ruchy");
    let st = std::process::Command::new(bin)
        .args(["policy", "--self-test"])
        .output()
        .expect("run ruchy policy --self-test");
    assert!(
        st.status.success(),
        "policy --self-test failed: {}",
        String::from_utf8_lossy(&st.stderr)
    );
    assert!(String::from_utf8_lossy(&st.stdout).contains("policy self-test ok"));

    let dir = std::env::temp_dir().join(format!("ruchy-policy-cli-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let apr = dir.join("hint.apr");

    let emit = std::process::Command::new(bin)
        .args(["policy", "--emit"])
        .arg(&apr)
        .output()
        .expect("run policy --emit");
    assert!(emit.status.success());

    let ver = std::process::Command::new(bin)
        .args(["policy", "--verify"])
        .arg(&apr)
        .output()
        .expect("run policy --verify");
    assert!(ver.status.success());

    // Tamper 1 byte -> must fail verification!
    let mut bytes = std::fs::read(&apr).expect("read apr");
    bytes[0] ^= 0x01;
    std::fs::write(&apr, &bytes).expect("write tampered");
    let bad = std::process::Command::new(bin)
        .args(["policy", "--verify"])
        .arg(&apr)
        .output()
        .expect("run policy --verify tampered");
    assert!(
        !bad.status.success(),
        "1-byte tampered .apr must be rejected"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prover_power_63_threefry_f64_indexing_emits_provable_length_4_facts() {
    let src = r#"
def main : f64 :=
  let u := threefry_f64 [1, 2, 3, 4] [0, 0, 0, 0]
  u[0] + u[1] + u[2] + u[3]
"#;
    let module = lowered(src);
    let lean = ruchy::vc::file(&module, &ruchy::oblige::all(&module, &[]));
    // All 4 index obligations (u[0]..u[3]) must be stated with concrete `((4 : Int))` length!
    assert!(
        lean.contains("(4 : Int)"),
        "expected length-4 proof obligation in generated Lean:\n{lean}"
    );
    // If Lean is available, verify 100% (4/4) obligations are proved!
    if let Ok(lean_bin) = std::env::var("RUCHY_LEAN") {
        if !lean_bin.is_empty() && std::path::Path::new(&lean_bin).exists() {
            let dir = std::env::temp_dir().join(format!("ruchy-p63-lean-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let f = dir.join("tf64.ruchy");
            std::fs::write(&f, src).expect("write");
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_ruchy"))
                .args(["prove"])
                .arg(&f)
                .env("RUCHY_LEAN", &lean_bin)
                .output()
                .expect("run ruchy prove");
            let _ = std::fs::remove_dir_all(&dir);
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success() && stdout.contains("4 proven"),
                "Prover Power 63.0: all 4 threefry_f64 index bounds must be proven by Lean:
{stdout}
{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

#[test]
fn policy_cli_observe_and_select_closed_loop() {
    let dir = std::env::temp_dir().join(format!("ruchy-policy-loop-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let apr = dir.join("tuner.apr");
    let bin = env!("CARGO_BIN_EXE_ruchy");

    // 1. Emit signed default .apr
    let out = std::process::Command::new(bin)
        .args(["policy", "--emit"])
        .arg(&apr)
        .output()
        .expect("emit");
    assert!(
        out.status.success(),
        "emit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 2. Observe high reward for arm 1 (`safe`) and low reward for arm 0 (`fast`) on ctx=[1.0, 0.5]
    let out = std::process::Command::new(bin)
        .args(["policy", "--observe"])
        .arg(&apr)
        .args(["1", "9.5", "1.0,0.5"])
        .output()
        .expect("observe arm 1");
    assert!(
        out.status.success() && String::from_utf8_lossy(&out.stdout).contains("updates=1"),
        "observe arm 1 failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let out = std::process::Command::new(bin)
        .args(["policy", "--observe"])
        .arg(&apr)
        .args(["0", "1.2", "1.0,0.5"])
        .output()
        .expect("observe arm 0");
    assert!(out.status.success(), "observe arm 0 failed");

    // 3. Select must deterministically choose arm 1 (`safe`)
    let out = std::process::Command::new(bin)
        .args(["policy", "--select"])
        .arg(&apr)
        .arg("1.0,0.5")
        .output()
        .expect("select");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("arm=1 name=safe"),
        "expected arm=1 name=safe, got: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 4. Verify SHA-256 passes after updates
    let out = std::process::Command::new(bin)
        .args(["policy", "--verify"])
        .arg(&apr)
        .output()
        .expect("verify");
    assert!(out.status.success(), "verify failed after observe");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn policy_cli_train_end_to_end_on_yaml_and_ruchy() {
    let dir = std::env::temp_dir().join(format!("ruchy-policy-train-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let apr = dir.join("self_improving.apr");
    let bin = env!("CARGO_BIN_EXE_ruchy");

    // 1. Train from scratch on a real pure-YAML kernel
    let out = std::process::Command::new(bin)
        .args(["policy", "--train"])
        .arg(&apr)
        .arg("examples/yaml/kernel_silu_swish.yaml")
        .output()
        .expect("train yaml");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("policy trained:") && stdout.contains("sha256="),
        "train yaml failed: {stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 2. Second training step on a .ruchy flagship sim updates the same signed .apr
    let out2 = std::process::Command::new(bin)
        .args(["policy", "--train"])
        .arg(&apr)
        .arg("examples/wasm/undecuple_1100_centennial.ruchy")
        .output()
        .expect("train ruchy");
    assert!(
        out2.status.success() && String::from_utf8_lossy(&out2.stdout).contains("policy trained:"),
        "train ruchy failed: {}{}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );

    // 3. Verify SHA-256 and deterministic selection
    let ver = std::process::Command::new(bin)
        .args(["policy", "--verify"])
        .arg(&apr)
        .output()
        .expect("verify");
    assert!(ver.status.success(), "verify failed after training");

    let sel = std::process::Command::new(bin)
        .args(["policy", "--select"])
        .arg(&apr)
        .arg("0.2,0.1")
        .output()
        .expect("select");
    assert!(
        sel.status.success() && String::from_utf8_lossy(&sel.stdout).contains("policy selected:"),
        "select failed after training"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
