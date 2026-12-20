//! Phase 6 — Embedded `ruchy lm` + Two-Binary `--self-play` + Hugging Face Export Gate:
//! 1. Central-difference `f64` numerical gradient vs analytic `backward()` relative error < 1e-6.
//! 2. 3 planted-bug falsifiers (negated grad, zeroed head grad, halved FFN grad) MUST fail.
//! 3. Deterministic `.apr` SHA-256 pretraining & 1-byte tamper rejection.
//! 4. Real two-binary `ruchy lm --self-play` over stdio JSON-RPC + RLVR oracle.
//! 5. `scripts/export-hf-bundle.sh --self-test` passes.

use ruchy::lm::model::{encode, TinyLm, CTX, D, FF, VOCAB};
use std::path::PathBuf;
use std::process::Command;

fn ruchy_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ruchy"))
}

fn max_rel_grad_err(lm: &TinyLm, tokens: &[usize], analytic: &[f64], indices: &[usize]) -> f64 {
    let eps = 1e-5_f64;
    let mut max_err = 0.0_f64;
    for &idx in indices {
        let mut p_plus = lm.clone();
        p_plus.params[idx] += eps;
        let l_plus = p_plus.forward_loss_and_grad(tokens).0;
        let mut p_minus = lm.clone();
        p_minus.params[idx] -= eps;
        let l_minus = p_minus.forward_loss_and_grad(tokens).0;
        let num = (l_plus - l_minus) / (2.0 * eps);
        let ana = analytic[idx];
        let denom = num.abs().max(ana.abs()).max(1e-7);
        let rel = (num - ana).abs() / denom;
        if rel > max_err {
            max_err = rel;
        }
    }
    max_err
}

#[test]
fn phase6_analytic_gradient_matches_central_difference_and_catches_3_planted_bugs() {
    let mut lm = TinyLm::new(1337);
    for w in &mut lm.params {
        *w *= 4.0;
    }
    let toks = encode("def main : Int := 2 + 2\n");
    let slice = &toks[..toks.len().min(CTX + 1)];
    let (loss, grads) = lm.forward_loss_and_grad(slice);
    assert!(loss.is_finite() && loss > 0.0);

    // Sample indices across ALL 9 parameter tensors (emb, pos, wq, wk, wv, wo, ff1, ff2, head)
    let off_pos = VOCAB * D;
    let off_wq = off_pos + CTX * D;
    let off_wk = off_wq + D * D;
    let off_wv = off_wk + D * D;
    let off_wo = off_wv + D * D;
    let off_ff1 = off_wo + D * D;
    let off_ff2 = off_ff1 + D * FF;
    let off_head = off_ff2 + FF * D;
    let sample = [
        slice[0] * D + 3,
        off_pos + D + 5,
        off_wq + 2 * D + 7,
        off_wk + 3 * D + 4,
        off_wv + 4 * D + 1,
        off_wo + 5 * D + 2,
        off_ff1 + FF + 6,
        off_ff2 + 3 * D + 9,
        off_head + 2 * VOCAB + slice[1],
    ];
    let err = max_rel_grad_err(&lm, slice, &grads, &sample);
    assert!(
        err < 1e-6,
        "analytic gradient failed central-difference check: max_rel_err={err}"
    );

    // Planted-bug falsifier 1: negated w_q gradient MUST fail
    let mut bug1 = grads.clone();
    bug1[off_wq + 2 * D + 7] = -bug1[off_wq + 2 * D + 7];
    assert!(
        max_rel_grad_err(&lm, slice, &bug1, &sample) > 1e-2,
        "falsifier 1 (negated w_q grad) should fail"
    );

    // Planted-bug falsifier 2: zeroed w_head gradient MUST fail
    let mut bug2 = grads.clone();
    bug2[off_head + 2 * VOCAB + slice[1]] = 0.0;
    assert!(
        max_rel_grad_err(&lm, slice, &bug2, &sample) > 1e-2,
        "falsifier 2 (zeroed w_head grad) should fail"
    );

    // Planted-bug falsifier 3: halved w_ff1 gradient MUST fail
    let mut bug3 = grads.clone();
    bug3[off_ff1 + FF + 6] *= 0.5;
    assert!(
        max_rel_grad_err(&lm, slice, &bug3, &sample) > 1e-2,
        "falsifier 3 (halved w_ff1 grad) should fail"
    );
}

#[test]
fn phase6_pretrain_determinism_tamper_rejection_and_two_binary_self_play() {
    let tmp = std::env::temp_dir().join("ruchy_phase6_lm_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let init_a = tmp.join("init_a.apr");
    let pre_a = tmp.join("pre_a.apr");
    let pre_b = tmp.join("pre_b.apr");
    let self_out = tmp.join("self_play.apr");

    // 1. Init deterministic .apr
    let r = Command::new(ruchy_bin())
        .args(["lm", "--init", init_a.to_str().unwrap(), "--seed", "77"])
        .output()
        .expect("lm --init");
    assert!(
        r.status.success(),
        "init: {}",
        String::from_utf8_lossy(&r.stderr)
    );

    // 2. Pretrain twice -> byte-identical .apr SHA-256 and strictly lower loss
    for out_p in [&pre_a, &pre_b] {
        let p = Command::new(ruchy_bin())
            .args([
                "lm",
                "--pretrain",
                init_a.to_str().unwrap(),
                "corpus",
                "--steps",
                "16",
                "--out",
                out_p.to_str().unwrap(),
            ])
            .output()
            .expect("lm --pretrain");
        assert!(
            p.status.success(),
            "pretrain: {}",
            String::from_utf8_lossy(&p.stderr)
        );
        let j = ruchy::json::read(&String::from_utf8_lossy(&p.stdout)).expect("json");
        let lb = match j.get("loss_before") {
            Some(ruchy::json::Json::Float(v)) => *v,
            _ => panic!("loss_before"),
        };
        let la = match j.get("loss_after") {
            Some(ruchy::json::Json::Float(v)) => *v,
            _ => panic!("loss_after"),
        };
        assert!(
            la < lb,
            "pretraining must reduce loss: before={lb} after={la}"
        );
    }
    let bytes_a = std::fs::read(&pre_a).expect("read a");
    let bytes_b = std::fs::read(&pre_b).expect("read b");
    assert_eq!(
        bytes_a, bytes_b,
        "deterministic pretraining must be byte-identical"
    );

    // 3. 1-byte tamper rejection
    let mut tampered = String::from_utf8(bytes_a).expect("utf8");
    tampered.replace_range(0..1, "X");
    assert!(
        TinyLm::from_apr_text(&tampered).is_err(),
        "1-byte tamper must fail"
    );

    // 4. Real two-binary self-play over stdio JSON-RPC
    let sp = Command::new(ruchy_bin())
        .args([
            "lm",
            "--self-play",
            init_a.to_str().unwrap(),
            pre_a.to_str().unwrap(),
            "--rounds",
            "4",
            "--out",
            self_out.to_str().unwrap(),
        ])
        .output()
        .expect("lm --self-play");
    assert!(
        sp.status.success(),
        "self-play failed: {}",
        String::from_utf8_lossy(&sp.stderr)
    );
    let sp_j = ruchy::json::read(&String::from_utf8_lossy(&sp.stdout)).expect("sp json");
    assert!(matches!(
        sp_j.get("ok"),
        Some(ruchy::json::Json::Bool(true))
    ));
    let out_txt = std::fs::read_to_string(&self_out).expect("read self_out");
    assert!(
        TinyLm::from_apr_text(&out_txt).is_ok(),
        "self-play output must be valid .apr"
    );

    // 5. Hugging Face export bundle --self-test
    let hf = Command::new("bash")
        .args(["scripts/export-hf-bundle.sh", "--self-test"])
        .output()
        .expect("hf self-test");
    assert!(
        hf.status.success(),
        "hf self-test failed: {}",
        String::from_utf8_lossy(&hf.stderr)
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
