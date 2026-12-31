//! Zero-dependency fresh unseen 5-target sealed benchmark harness (`#773`).
//!
//! Provides 25 balanced unseen tasks across 5 backends (`Rust`, `Ptx`, `Asm`,
//! `Rattle`, `Lean`), pure-Rust FIPS 180-4 SHA-256 + 5-gram contamination
//! checking, unbiased Chen et al. `pass@k` scoring, and sanitized JSON/Markdown
//! leaderboard rendering.

#![forbid(unsafe_code)]

mod contamination;
mod error;
mod score;
mod tasks;

pub use contamination::{
    check_contamination, normalize_tokens, sha256_bytes, sha256_hex, token_ngrams,
    ContaminationLeak, ContaminationReport, LeakReason, MAX_CORPUS_BYTES, NGRAM_SIZE,
};
pub use error::BenchError;
pub use score::{
    escape_json_str, pass_at_k, render_json_scorecard, render_markdown_leaderboard,
    sanitize_md_cell, score_trials, SuiteScorecard, TargetSummary, TrialOutcome,
};
pub use tasks::{
    fresh_sealed_suite, validate_suite, SealedTask, TargetKind, TestVector, VectorSpec,
    MAX_PROMPT_BYTES, MAX_VECTORS_PER_TASK, TASKS_PER_TARGET,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_suite_is_valid_unique_and_balanced_5x5() {
        let suite = fresh_sealed_suite();
        assert_eq!(suite.len(), 25);
        validate_suite(&suite).expect("canonical suite must validate");

        for target in TargetKind::ALL {
            let count = suite.iter().filter(|t| t.target == target).count();
            assert_eq!(count, 5, "target {} count", target.as_str());
        }
    }

    #[test]
    fn validate_suite_rejects_duplicates_unbalanced_and_empty_fields() {
        assert_eq!(validate_suite(&[]), Err(BenchError::EmptySuite));

        let mut dup = fresh_sealed_suite();
        dup[1].id = dup[0].id.clone();
        assert_eq!(
            validate_suite(&dup),
            Err(BenchError::DuplicateTaskId(dup[0].id.clone()))
        );

        let mut unbal = fresh_sealed_suite();
        unbal.pop();
        assert_eq!(
            validate_suite(&unbal),
            Err(BenchError::UnbalancedTargets {
                target: "lean",
                got: 4,
                expected: 5,
            })
        );

        let mut bad_slug = fresh_sealed_suite();
        bad_slug[0].id = "BAD SLUG!".to_string();
        assert_eq!(
            validate_suite(&bad_slug),
            Err(BenchError::InvalidTaskId("BAD SLUG!".to_string()))
        );

        let mut empty_prompt = fresh_sealed_suite();
        empty_prompt[0].prompt = "   ".to_string();
        assert_eq!(
            validate_suite(&empty_prompt),
            Err(BenchError::EmptyField {
                task_id: empty_prompt[0].id.clone(),
                field: "prompt",
            })
        );
    }

    #[test]
    fn sha256_matches_nist_fips_180_4_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn contamination_detects_exact_and_paraphrased_5gram_leaks_and_passes_clean_corpus() {
        let suite = fresh_sealed_suite();

        // Clean unrelated corpus passes with zero leaks.
        let clean_corpus = [
            "The quick brown fox jumps over the lazy dog in a sunlit meadow.",
            "HTTP/2 header compression uses HPACK static and dynamic Huffman tables.",
        ];
        let clean_rep = check_contamination(&suite, &clean_corpus, 0.15).expect("clean check");
        assert!(
            clean_rep.is_clean(),
            "unexpected leaks: {:?}",
            clean_rep.leaks
        );

        // Exact copy (modulo punctuation/casing) caught by ExactHash.
        let exact_copy = suite[0].prompt.to_ascii_uppercase();
        let exact_rep = check_contamination(&suite, &[exact_copy.as_str()], 0.20).expect("exact");
        assert!(!exact_rep.is_clean());
        assert_eq!(exact_rep.leaks[0].task_id, suite[0].id);
        assert!(matches!(
            exact_rep.leaks[0].reason,
            LeakReason::ExactHash { .. }
        ));

        // Paraphrased copy with shared 5-grams caught by NgramOverlap.
        let paraphrase = format!("Extra prefix words here: {} and suffix.", suite[3].prompt);
        let para_rep =
            check_contamination(&suite, &[paraphrase.as_str()], 0.20).expect("paraphrase");
        assert!(!para_rep.is_clean());
        assert_eq!(para_rep.leaks[0].task_id, suite[3].id);
        assert!(matches!(
            para_rep.leaks[0].reason,
            LeakReason::NgramOverlap { .. }
        ));

        // Invalid threshold rejected.
        assert!(matches!(
            check_contamination(&suite, &[], -0.1),
            Err(BenchError::InvalidThreshold(_))
        ));
        assert!(matches!(
            check_contamination(&suite, &[], f64::NAN),
            Err(BenchError::InvalidThreshold(_))
        ));
    }

    #[test]
    fn pass_at_k_matches_chen_unbiased_formula_and_rejects_invalid_domains() {
        assert_eq!(pass_at_k(10, 0, 1).unwrap(), 0.0);
        assert_eq!(pass_at_k(10, 10, 5).unwrap(), 1.0);
        assert_eq!(pass_at_k(10, 8, 3).unwrap(), 1.0); // n - c = 2 < k = 3

        // n=10, c=3, k=2 => 1 - (7/10)*(6/9) = 1 - 42/90 = 48/90 = 8/15
        let got = pass_at_k(10, 3, 2).unwrap();
        let want = 8.0 / 15.0;
        assert!((got - want).abs() < 1e-12, "got {got}, want {want}");

        assert_eq!(
            pass_at_k(10, 3, 0),
            Err(BenchError::InvalidPassAtK { n: 10, c: 3, k: 0 })
        );
        assert_eq!(
            pass_at_k(2, 1, 3),
            Err(BenchError::InvalidPassAtK { n: 2, c: 1, k: 3 })
        );
        assert_eq!(
            pass_at_k(5, 6, 1),
            Err(BenchError::InvalidPassAtK { n: 5, c: 6, k: 1 })
        );
    }

    #[test]
    fn score_trials_renders_json_and_markdown_and_sanitizes_hostile_cells() {
        let suite = fresh_sealed_suite();
        let mut trials = Vec::new();
        for t in &suite {
            // 2 trials per task: 1 pass, 1 fail -> pass@1 = 0.5, pass@2 = 1.0
            trials.push(TrialOutcome {
                task_id: t.id.clone(),
                target: t.target,
                passed: true,
                cot_valid: true,
                latency_ms: 40,
            });
            trials.push(TrialOutcome {
                task_id: t.id.clone(),
                target: t.target,
                passed: false,
                cot_valid: true,
                latency_ms: 60,
            });
        }

        let card = score_trials(&suite, &trials, 2).expect("score ok");
        assert_eq!(card.total_tasks, 25);
        assert_eq!(card.total_trials, 50);
        assert!((card.composite_pass_at_1 - 0.5).abs() < 1e-12);
        assert!((card.composite_pass_at_k - 1.0).abs() < 1e-12);
        assert!((card.cot_schema_rate - 1.0).abs() < 1e-12);

        let json = render_json_scorecard(&card);
        assert!(json.contains("\"composite_pass_at_1\":0.500000"));
        assert!(json.contains("\"target\":\"lean\""));

        let md = render_markdown_leaderboard(&card);
        assert!(md.contains("| `rust` | 5 | 10 | 50.00% | 100.00% | 100.00% | 50.0 ms |"));

        // Reject unknown task ID and target mismatch.
        let bad_unknown = vec![TrialOutcome {
            task_id: "nonexistent".to_string(),
            target: TargetKind::Rust,
            passed: true,
            cot_valid: true,
            latency_ms: 1,
        }];
        assert_eq!(
            score_trials(&suite, &bad_unknown, 1),
            Err(BenchError::UnknownTaskId("nonexistent".to_string()))
        );

        let bad_target = vec![TrialOutcome {
            task_id: suite[0].id.clone(),
            target: TargetKind::Lean,
            passed: true,
            cot_valid: true,
            latency_ms: 1,
        }];
        assert!(matches!(
            score_trials(&suite, &bad_target, 1),
            Err(BenchError::TargetMismatch { .. })
        ));

        // JSON & Markdown injection sanitization checks.
        assert_eq!(
            escape_json_str("a\"b\\c\n\t\x01"),
            "\"a\\\"b\\\\c\\n\\t\\u0001\""
        );
        assert_eq!(sanitize_md_cell(""), "(empty)");
        assert_eq!(sanitize_md_cell(" "), "` `");
        let hostile = sanitize_md_cell("x\n| inject |\r`tick`\\|\x1b\u{202e}\u{2028}");
        assert!(!hostile.contains('\n'));
        assert!(!hostile.contains('\r'));
        assert!(!hostile.contains('\x1b'));
        assert!(hostile.starts_with("``") && hostile.ends_with("``"));
        assert!(hostile.contains("\\\\\\|"));
        assert!(hostile.contains("\\u{202e}"));
        assert!(hostile.contains("\\u{2028}"));
    }
}
