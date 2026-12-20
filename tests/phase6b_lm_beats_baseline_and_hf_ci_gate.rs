//! Phase 6B — Held-out LM perplexity vs uniform baseline + CI Hugging Face self-test gate.

use ruchy::lm::model::{encode, TinyLm, CTX, VOCAB};
use std::path::PathBuf;

fn fnv1a_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn phase6b_lm_pretraining_beats_uniform_and_improves_heldout_loss() {
    let mut files: Vec<PathBuf> = std::fs::read_dir("corpus")
        .expect("corpus dir")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("ruchy"))
        .collect();
    files.sort();
    assert!(
        files.len() >= 8,
        "need >= 8 corpus files for held-out split"
    );

    // Deterministic filename-hash split (75% train, 25% held-out, zero leakage)
    let mut train = Vec::new();
    let mut held_out = Vec::new();
    for f in &files {
        let name = f.file_name().unwrap().to_str().unwrap();
        let toks = encode(&std::fs::read_to_string(f).expect("read"));
        if toks.len() < 2 {
            continue;
        }
        let slice = toks[..toks.len().min(CTX + 1)].to_vec();
        if fnv1a_hash(name).is_multiple_of(4) {
            held_out.push(slice);
        } else {
            train.push(slice);
        }
    }
    assert!(!train.is_empty() && !held_out.is_empty(), "non-empty split");

    let mut lm = TinyLm::new(2026);
    let eval_mean = |m: &TinyLm| -> f64 {
        let sum: f64 = held_out.iter().map(|s| m.forward_loss_and_grad(s).0).sum();
        sum / (held_out.len() as f64)
    };
    let loss_before = eval_mean(&lm);
    let uniform_ce = (VOCAB as f64).ln();

    // 48 deterministic SGD steps strictly on the train split
    for step in 0..48 {
        let s = &train[step % train.len()];
        let (_, g) = lm.forward_loss_and_grad(s);
        lm.step_sgd(&g, 0.12);
    }
    let loss_after = eval_mean(&lm);
    assert!(
        loss_after < loss_before,
        "held-out loss must strictly improve: before={loss_before:.4} after={loss_after:.4}"
    );
    assert!(
        loss_after < uniform_ce,
        "held-out loss must beat uniform baseline: after={loss_after:.4} uniform={uniform_ce:.4}"
    );
}
