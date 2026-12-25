//! Phase 6C — Anti-hack RLVR reward oracle + Best-of-4 GRPO two-binary self-play
//! proving `verified_proposals > 0` when a trained teacher teaches a student over stdio JSON-RPC.

use ruchy::lm::model::{encode, TinyLm, CTX};
use ruchy::lm::self_play::rlvr_reward;
use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

#[test]
fn phase6c_rlvr_oracle_scores_correctness_and_efficiency_strictly() {
    let short_ok = rlvr_reward("def main : Int := 2 + 2\n", Some("4"));
    let long_ok = rlvr_reward(
        "def main : Int :=\n  let a := 1\n  let b := 1\n  let c := 1\n  let d := 1\n  a + b + c + d\n",
        Some("4"),
    );
    assert!(short_ok > 1.0 && short_ok <= 1.25, "short_ok={short_ok}");
    assert!(
        long_ok > 1.0 && long_ok <= short_ok,
        "concise must beat verbose: {short_ok} vs {long_ok}"
    );
    assert_eq!(
        rlvr_reward("def main : Int := 2 + 3\n", Some("4")),
        0.0,
        "wrong output = 0"
    );
    assert_eq!(
        rlvr_reward("def main : Int := ???\n", Some("4")),
        0.0,
        "parse error = 0"
    );
    assert_eq!(
        rlvr_reward("def main : Int := true\n", Some("4")),
        0.0,
        "type error = 0"
    );
}

#[test]
fn phase6c_trained_teacher_achieves_verified_proposals_gt_zero_in_two_binary_self_play() {
    let tmp = std::env::temp_dir().join("ruchy_phase6c_grpo");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    // Train a teacher checkpoint briefly on the exact task target so it can emit valid Ruchy!
    let mut teacher = TinyLm::new(42);
    let toks = encode("def main : Int := 2 + 2\n");
    let slice = &toks[..toks.len().min(CTX + 1)];
    for _ in 0..120 {
        let (_, g) = teacher.forward_loss_and_grad(slice);
        assert!(teacher.step_sgd(&g, 0.25));
    }
    let teacher_path = tmp.join("teacher.apr");
    let student_path = tmp.join("student.apr");
    let out_path = tmp.join("promoted.apr");
    std::fs::write(&teacher_path, teacher.to_apr_text()).expect("write teacher");
    std::fs::write(&student_path, TinyLm::new(7).to_apr_text()).expect("write student");

    let out = Command::new(ruchy_bin())
        .args([
            "lm",
            "--self-play",
            student_path.to_str().unwrap(),
            teacher_path.to_str().unwrap(),
            "--rounds",
            "3",
            "--out",
            out_path.to_str().unwrap(),
        ])
        .output()
        .expect("lm --self-play");
    assert!(
        out.status.success(),
        "self-play failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let j = ruchy::json::read(&String::from_utf8_lossy(&out.stdout)).expect("json");
    let vp = match j.get("verified_proposals") {
        Some(ruchy::json::Json::Int(n)) => *n,
        other => panic!("missing verified_proposals: {other:?}"),
    };
    assert!(
        vp >= 1,
        "trained teacher MUST produce >= 1 verified proposal in two-binary self-play, got {vp}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
