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
    check_contamination, normalize_exact_text, normalize_tokens, sha256_bytes, sha256_hex,
    token_ngrams, ContaminationLeak, ContaminationReport, LeakReason, MAX_CORPUS_BYTES,
    MAX_CORPUS_DOCS, MAX_LEAKS, MAX_TASKS, MAX_TASK_TEXT_BYTES, NGRAM_SIZE,
};
pub use error::BenchError;
pub use score::{
    escape_json_str, pass_at_k, render_json_scorecard, render_markdown_leaderboard,
    sanitize_md_cell, score_trials, SuiteScorecard, TargetSummary, TrialOutcome, MAX_RENDER_BYTES,
    MAX_RENDER_TARGETS,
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
        // Streaming SHA-256 block-padding boundary lengths: 55, 56, 63, 64, 65, 120, 128 bytes of 'a'.
        let expected_boundaries = [
            (
                55usize,
                "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318",
            ),
            (
                56usize,
                "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a",
            ),
            (
                63usize,
                "7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34",
            ),
            (
                64usize,
                "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb",
            ),
            (
                65usize,
                "635361c48bb9eab14198e76ea8ab7f1a41685d6ad62aa9146d301d4f17eb0ae0",
            ),
            (
                120usize,
                "2f3d335432c70b580af0e8e1b3674a7c020d683aa5f73aaaedfdc55af904c21c",
            ),
            (
                128usize,
                "6836cf13bac400e9105071cd6af47084dfacad4e5e302c94bfed24e013afb73e",
            ),
        ];
        for (len, want) in expected_boundaries {
            let buf = vec![b'a'; len];
            assert_eq!(sha256_hex(&buf), want, "sha256 mismatch at len={len}");
        }
    }

    #[test]
    fn contamination_catches_dilution_short_prompts_and_zero_width_bypass() {
        let suite = fresh_sealed_suite();

        // Corpus dilution: concatenating all 25 prompts into one large doc must catch all 25!
        let all_25: String = suite
            .iter()
            .map(|t| t.prompt.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let diluted = check_contamination(&suite, &[all_25.as_str()], 0.20).expect("diluted");
        assert_eq!(
            diluted.leaks.len(),
            25,
            "expected all 25 tasks caught in concatenated doc, got {}",
            diluted.leaks.len()
        );

        // Zero-width space injection inside tokens must still be caught.
        let zwsp_prompt = suite[0].prompt.replace(' ', "\u{200B} ");
        let zwsp_rep = check_contamination(&suite, &[zwsp_prompt.as_str()], 0.20).expect("zwsp");
        assert!(!zwsp_rep.is_clean());
        assert_eq!(zwsp_rep.leaks[0].task_id, suite[0].id);

        // Exact hash distinguishes operators and handles non-ASCII symbols.
        assert_ne!(normalize_exact_text("a + b"), normalize_exact_text("a - b"));
        assert!(!normalize_exact_text("∀ ∧ ∨ ¬").is_empty());

        // Short (<5-token) prompt containment caught via effective_n.
        let mut short_task = suite[0].clone();
        short_task.id = "short-task".to_string();
        short_task.prompt = "prove clamp bounds".to_string();
        let short_rep = check_contamination(
            &[short_task],
            &["This document explains how to prove clamp bounds in Lean 4."],
            0.20,
        )
        .expect("short");
        assert!(!short_rep.is_clean());

        // CorpusTooLarge enforced.
        let huge = "a".repeat(MAX_CORPUS_BYTES + 1);
        assert!(matches!(
            check_contamination(&suite, &[huge.as_str()], 0.20),
            Err(BenchError::CorpusTooLarge { .. })
        ));
    }

    #[test]
    fn pass_at_k_extreme_precision_symmetry_and_scorecard_hardening() {
        // Large n with k=1 retains non-zero precision (2^-54 > 0.0).
        let tiny = pass_at_k(1usize << 54, 1, 1).expect("k=1");
        assert!(tiny > 0.0 && tiny < 1e-15);

        // O(min(k, c)) symmetry: c=1, k=usize::MAX-1 finishes in 1 step!
        let sym = pass_at_k(usize::MAX, 1, usize::MAX - 1).expect("sym");
        assert!((sym - 1.0).abs() < 1e-12);

        // DuplicateTaskId rejected in score_trials.
        let mut dup_suite = fresh_sealed_suite();
        dup_suite[1].id = dup_suite[0].id.clone();
        assert_eq!(
            score_trials(&dup_suite, &[], 1),
            Err(BenchError::DuplicateTaskId(dup_suite[0].id.clone()))
        );

        // InsufficientTrials rejected in score_trials.
        let suite = fresh_sealed_suite();
        assert!(matches!(
            score_trials(&suite, &[], 1),
            Err(BenchError::InsufficientTrials { .. })
        ));

        // Non-finite floats in Markdown render as "n/a" (never "NaN%"/"inf%"),
        // and JSON escapes DEL, C1, LS/PS, and Bidi controls.
        let bad_card = SuiteScorecard {
            k: 1,
            total_tasks: 1,
            total_trials: 1,
            per_target: vec![TargetSummary {
                target: TargetKind::Rust,
                tasks: 1,
                trials: 1,
                passed_trials: 0,
                pass_at_1: f64::NAN,
                pass_at_k: f64::INFINITY,
                cot_schema_rate: f64::NEG_INFINITY,
                mean_latency_ms: f64::NAN,
            }],
            composite_pass_at_1: f64::NAN,
            composite_pass_at_k: f64::INFINITY,
            cot_schema_rate: f64::NAN,
        };
        let md = render_markdown_leaderboard(&bad_card);
        assert!(!md.contains("NaN") && !md.contains("inf"));
        assert!(md.contains("n/a"));

        let escaped = escape_json_str("a\x7f\u{0085}\u{2028}\u{2029}\u{202e}b");
        assert!(escaped.contains("\\u007f"));
        assert!(escaped.contains("\\u0085"));
        assert!(escaped.contains("\\u2028"));
        assert!(escaped.contains("\\u2029"));
        assert!(escaped.contains("\\u202e"));
    }

    #[test]
    fn r2_hardening_early_exit_invisible_strip_sig_leaks_and_cached_short_tasks() {
        // Early-exit pass@k for huge n, c, k returns 1.0 instantaneously.
        assert_eq!(pass_at_k(100_000_000, 50_000_000, 50_000_000).unwrap(), 1.0);
        assert_eq!(
            pass_at_k(usize::MAX, 1usize << 62, 1usize << 62).unwrap(),
            1.0
        );

        // Invisible-character bypass prevention (\u{2060}, \u{200E}, \u{202E}, \u{034F}).
        let suite = fresh_sealed_suite();
        for inv in ["\u{2060}", "\u{200E}", "\u{202E}", "\u{034F}"] {
            let obfuscated = suite[0].prompt.replace('e', &format!("e{inv}"));
            let rep = check_contamination(&suite, &[obfuscated.as_str()], 0.20).expect("inv");
            assert!(!rep.is_clean(), "invisible {inv:?} bypassed detection");
            assert_eq!(rep.leaks[0].task_id, suite[0].id);
        }

        // Invisible-only prompt rejected by validate_suite.
        let mut inv_suite = fresh_sealed_suite();
        inv_suite[0].prompt = "\u{200B}\u{2060}\u{FEFF}   ".to_string();
        assert_eq!(
            validate_suite(&inv_suite),
            Err(BenchError::EmptyField {
                task_id: inv_suite[0].id.clone(),
                field: "prompt",
            })
        );

        // Verbatim contract_signature leak (lean-03-prefix-monotone) caught!
        let lean3 = suite
            .iter()
            .find(|t| t.id == "lean-03-prefix-monotone")
            .expect("lean-03");
        let sig_doc = format!(
            "Some unrelated prose. {} End of proof.",
            lean3.contract_signature
        );
        let sig_rep = check_contamination(&suite, &[sig_doc.as_str()], 0.20).expect("sig");
        assert!(!sig_rep.is_clean());
        assert!(sig_rep
            .leaks
            .iter()
            .any(|l| l.task_id == "lean-03-prefix-monotone"));

        // 200 short (<5-token) tasks against a multi-kB doc complete cleanly via per-doc cache.
        let short_tasks: Vec<SealedTask> = (0..200)
            .map(|i| {
                let mut t = suite[0].clone();
                t.id = format!("short-{i:03}");
                t.prompt = format!("alpha beta gamma{i}");
                t.contract_signature = format!("fn f{i}");
                t
            })
            .collect();
        let big_doc = "delta epsilon zeta eta theta ".repeat(400);
        let rep = check_contamination(&short_tasks, &[big_doc.as_str()], 0.20).expect("200 short");
        assert!(rep.is_clean());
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
