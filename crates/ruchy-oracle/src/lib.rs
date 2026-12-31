//! Zero-dependency pure-Rust ML Error Oracle for Ruchy 5.0.
//!
//! Classifies compiler, verifier, effect, WASM, and runtime diagnostics into
//! [`ErrorCategory`] using a deterministic CART Random Forest trained over
//! fixed-width [`ErrorFeatures`], and provides actionable fix suggestions and
//! compact, checksummed binary serialization.

#![forbid(unsafe_code)]

pub mod categories;
pub mod corpus;
pub mod features;
pub mod forest;

pub use categories::{ErrorCategory, NUM_CLASSES};
pub use corpus::{evaluate_kfold, generate_synthetic_corpus, CvMetrics, DiagnosticSample, Oracle};
pub use features::{ErrorFeatures, FEATURE_DIM, MAX_INPUT_BYTES};
pub use forest::{
    OracleConfig, OracleError, RandomForest, MAX_DEPTH, MAX_MODEL_BYTES, MAX_NODES_PER_TREE,
    MAX_TREES, MODEL_MAGIC, MODEL_VERSION,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forest::fnv1a_64;

    #[test]
    fn category_round_trip_and_metadata() {
        assert_eq!(ErrorCategory::ALL.len(), NUM_CLASSES);
        for (idx, &cat) in ErrorCategory::ALL.iter().enumerate() {
            assert_eq!(cat.index(), idx);
            assert_eq!(ErrorCategory::from_index(idx), Some(cat));
            assert_eq!(ErrorCategory::from_label(cat.to_label()), cat);
            assert!(!cat.fix_suggestion().is_empty());
            assert!(!cat.phase_name().is_empty());
        }
        assert_eq!(ErrorCategory::from_index(NUM_CLASSES), None);
        assert_eq!(ErrorCategory::from_label(200), ErrorCategory::Unknown);
        assert_eq!(ErrorCategory::Unknown.index(), NUM_CLASSES);
        assert_eq!(ErrorCategory::Unknown.phase_name(), "unknown");
    }

    #[test]
    fn feature_extractor_bounds_huge_inputs() {
        let huge = "a".repeat(MAX_INPUT_BYTES * 4);
        let f = ErrorFeatures::extract("runtime", "E0901", &huge, &huge, 999_999);
        assert_eq!(f.len(), FEATURE_DIM);
        assert!(f.iter().all(|v| v.is_finite()));
        assert!((f[8] - 1.0).abs() <= f32::EPSILON);
    }

    #[test]
    fn five_fold_cv_exceeds_ninety_percent_and_is_deterministic() {
        let corpus = generate_synthetic_corpus(15, 2026);
        assert_eq!(corpus.len(), 15 * NUM_CLASSES);

        let cfg = OracleConfig {
            n_trees: 32,
            max_depth: 14,
            min_samples_split: 2,
            max_features: 12,
            seed: 42,
        };
        let m1 = evaluate_kfold(&corpus, &cfg, 5).expect("5-fold CV succeeds");
        let m2 = evaluate_kfold(&corpus, &cfg, 5).expect("deterministic repeat succeeds");
        eprintln!(
            "5-fold CV: accuracy={:.4}, macro_f1={:.4}, std_dev={:.4}, n={}",
            m1.accuracy, m1.macro_f1, m1.std_dev, m1.total_samples
        );
        assert_eq!(
            m1, m2,
            "CV metrics must be strictly deterministic for the same seed"
        );
        assert!(
            m1.accuracy >= 0.90,
            "expected 5-fold CV accuracy >= 0.90, got {:.4}",
            m1.accuracy
        );
        assert!(
            m1.macro_f1 >= 0.90,
            "expected 5-fold CV macro-F1 >= 0.90, got {:.4}",
            m1.macro_f1
        );
        assert_eq!(m1.fold_accuracies.len(), 5);
        assert_eq!(m1.total_samples, corpus.len());
    }

    #[test]
    fn oracle_serialization_round_trip_and_size_cap() {
        let corpus = generate_synthetic_corpus(12, 777);
        let cfg = OracleConfig {
            n_trees: 32,
            max_depth: 14,
            min_samples_split: 2,
            max_features: 12,
            seed: 1337,
        };
        let oracle = Oracle::train(&corpus, &cfg).expect("train succeeds");
        let bytes = oracle.save_bytes();
        eprintln!("serialized model bytes: {}", bytes.len());
        assert!(
            bytes.len() < 1_000_000,
            "serialized model must be < 1 MB, got {} bytes",
            bytes.len()
        );
        assert_eq!(&bytes[..4], MODEL_MAGIC);

        let loaded = Oracle::load_bytes(&bytes).expect("load_bytes succeeds");
        assert_eq!(oracle, loaded);

        for sample in corpus.iter().step_by(7) {
            let p1 = oracle.classify(
                &sample.phase,
                &sample.error_code,
                &sample.message,
                &sample.source_line,
                sample.line_number,
            );
            let p2 = loaded.classify(
                &sample.phase,
                &sample.error_code,
                &sample.message,
                &sample.source_line,
                sample.line_number,
            );
            assert_eq!(p1, p2, "loaded oracle predictions must match exactly");
        }

        let (cat, conf, fix) = loaded.suggest_fix(
            "runtime",
            "E0901",
            "runtime fault: division by zero evaluating `x`",
            "let x = y / 0;",
            12,
        );
        assert_eq!(cat, ErrorCategory::RuntimeDivisionByZero);
        assert!(conf > 0.5);
        assert!(fix.contains("zero"));

        let top3 = loaded.top_k(
            "verify",
            "E0501",
            "verification failed: `requires` precondition of `step` not established",
            "requires n > 0",
            4,
            3,
        );
        assert_eq!(top3.len(), 3);
        assert_eq!(top3[0].0, ErrorCategory::VerifyRequiresFailed);
    }

    #[test]
    fn config_validation_rejects_invalid_values() {
        assert!(matches!(
            OracleConfig {
                n_trees: 0,
                ..OracleConfig::default()
            }
            .validate(),
            Err(OracleError::InvalidConfig(_))
        ));
        assert!(matches!(
            OracleConfig {
                n_trees: MAX_TREES + 1,
                ..OracleConfig::default()
            }
            .validate(),
            Err(OracleError::InvalidConfig(_))
        ));
        assert!(matches!(
            OracleConfig {
                max_depth: 0,
                ..OracleConfig::default()
            }
            .validate(),
            Err(OracleError::InvalidConfig(_))
        ));
        assert!(matches!(
            OracleConfig {
                max_depth: MAX_DEPTH + 1,
                ..OracleConfig::default()
            }
            .validate(),
            Err(OracleError::InvalidConfig(_))
        ));
        assert!(matches!(
            OracleConfig {
                min_samples_split: 1,
                ..OracleConfig::default()
            }
            .validate(),
            Err(OracleError::InvalidConfig(_))
        ));
        assert!(matches!(
            OracleConfig {
                max_features: FEATURE_DIM + 1,
                ..OracleConfig::default()
            }
            .validate(),
            Err(OracleError::InvalidConfig(_))
        ));
    }

    fn resign_blob(payload: &[u8]) -> Vec<u8> {
        let mut out = payload.to_vec();
        let sum = fnv1a_64(payload);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }

    #[test]
    fn adversarial_deserialization_never_panics_and_rejects_all_corruption() {
        let corpus = generate_synthetic_corpus(4, 99);
        let cfg = OracleConfig {
            n_trees: 4,
            max_depth: 6,
            min_samples_split: 2,
            max_features: 8,
            seed: 7,
        };
        let oracle = Oracle::train(&corpus, &cfg).expect("train");
        let valid = oracle.save_bytes();
        let valid_payload = &valid[..valid.len() - 8];

        // 1. Bad magic (with valid checksum).
        let mut bad_magic = valid_payload.to_vec();
        bad_magic[0] = b'X';
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&bad_magic)),
            Err(OracleError::CorruptModel(_))
        ));

        // 2. Bad version (with valid checksum).
        let mut bad_ver = valid_payload.to_vec();
        bad_ver[4..6].copy_from_slice(&99u16.to_le_bytes());
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&bad_ver)),
            Err(OracleError::CorruptModel(_))
        ));

        // 3. Bad checksum.
        let mut bad_sum = valid.clone();
        let last = bad_sum.len() - 1;
        bad_sum[last] ^= 0xFF;
        assert!(matches!(
            Oracle::load_bytes(&bad_sum),
            Err(OracleError::CorruptModel(_))
        ));

        // 4. Truncated buffer at every prefix length.
        for len in [0, 1, 4, 12, 19, 24, valid.len() / 2, valid.len() - 1] {
            assert!(matches!(
                Oracle::load_bytes(&valid[..len]),
                Err(OracleError::CorruptModel(_))
            ));
        }

        // 5. Trailing garbage (with recomputed checksum).
        let mut trailing = valid_payload.to_vec();
        trailing.push(0xAA);
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&trailing)),
            Err(OracleError::CorruptModel(_))
        ));

        // 6. Out-of-range feature index in split node.
        let mut bad_feat = Vec::new();
        bad_feat.extend_from_slice(MODEL_MAGIC);
        bad_feat.extend_from_slice(&MODEL_VERSION.to_le_bytes());
        bad_feat.extend_from_slice(&(FEATURE_DIM as u16).to_le_bytes());
        bad_feat.extend_from_slice(&(NUM_CLASSES as u16).to_le_bytes());
        bad_feat.extend_from_slice(&1u16.to_le_bytes()); // 1 tree
        bad_feat.extend_from_slice(&3u32.to_le_bytes()); // 3 nodes
        bad_feat.push(1u8); // split
        bad_feat.extend_from_slice(&(FEATURE_DIM as u16).to_le_bytes()); // out of range!
        bad_feat.extend_from_slice(&0.5_f32.to_le_bytes());
        bad_feat.extend_from_slice(&1u32.to_le_bytes());
        bad_feat.extend_from_slice(&2u32.to_le_bytes());
        bad_feat.extend_from_slice(&[0u8, 1u8, 0u8, 1u8, 0u8]); // leaf
        bad_feat.extend_from_slice(&[0u8, 1u8, 1u8, 1u8, 0u8]); // leaf
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&bad_feat)),
            Err(OracleError::CorruptModel(_))
        ));

        // 7. NaN threshold in split node.
        let mut nan_thresh = bad_feat.clone();
        nan_thresh[17..19].copy_from_slice(&0u16.to_le_bytes()); // valid feature 0
        nan_thresh[19..23].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&nan_thresh)),
            Err(OracleError::CorruptModel(_))
        ));

        // 8. Oversized node count (> MAX_NODES_PER_TREE).
        let mut huge_nodes = Vec::new();
        huge_nodes.extend_from_slice(MODEL_MAGIC);
        huge_nodes.extend_from_slice(&MODEL_VERSION.to_le_bytes());
        huge_nodes.extend_from_slice(&(FEATURE_DIM as u16).to_le_bytes());
        huge_nodes.extend_from_slice(&(NUM_CLASSES as u16).to_le_bytes());
        huge_nodes.extend_from_slice(&1u16.to_le_bytes());
        huge_nodes.extend_from_slice(&((MAX_NODES_PER_TREE as u32) + 1).to_le_bytes());
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&huge_nodes)),
            Err(OracleError::CorruptModel(_))
        ));

        // 9. Cyclic child index (left == node_idx).
        let mut cyclic = bad_feat.clone();
        cyclic[17..19].copy_from_slice(&0u16.to_le_bytes());
        cyclic[23..27].copy_from_slice(&0u32.to_le_bytes()); // self-loop!
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&cyclic)),
            Err(OracleError::CorruptModel(_))
        ));

        // 10. Oversized total blob (> MAX_MODEL_BYTES).
        let oversized = vec![0u8; MAX_MODEL_BYTES + 1];
        assert!(matches!(
            Oracle::load_bytes(&oversized),
            Err(OracleError::CorruptModel(_))
        ));

        // 11. Degenerate split with identical children (left == right).
        let mut same_child = bad_feat.clone();
        same_child[17..19].copy_from_slice(&0u16.to_le_bytes()); // valid feature 0
        same_child[27..31].copy_from_slice(&1u32.to_le_bytes()); // right = left = 1
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&same_child)),
            Err(OracleError::CorruptModel(_))
        ));

        // 12. Truncated header claiming 256 trees in a 20-byte blob (allocation-bomb guard).
        let mut bomb = Vec::new();
        bomb.extend_from_slice(MODEL_MAGIC);
        bomb.extend_from_slice(&MODEL_VERSION.to_le_bytes());
        bomb.extend_from_slice(&(FEATURE_DIM as u16).to_le_bytes());
        bomb.extend_from_slice(&(NUM_CLASSES as u16).to_le_bytes());
        bomb.extend_from_slice(&256u16.to_le_bytes());
        assert!(matches!(
            Oracle::load_bytes(&resign_blob(&bomb)),
            Err(OracleError::CorruptModel(_))
        ));
    }

    #[test]
    fn deep_tree_respects_node_cap_and_round_trips() {
        // 5000 unique points with alternating classes force splits up to MAX_NODES_PER_TREE.
        let mut samples = Vec::with_capacity(5000);
        for i in 0..5000usize {
            let mut x = [0.0_f32; FEATURE_DIM];
            #[allow(clippy::cast_precision_loss)]
            {
                x[0] = i as f32;
                x[1] = ((i * 37) % 997) as f32;
            }
            let cat = ErrorCategory::from_index(i % NUM_CLASSES).expect("valid class");
            samples.push((x, cat));
        }
        let cfg = OracleConfig {
            n_trees: 2,
            max_depth: MAX_DEPTH,
            min_samples_split: 2,
            max_features: 2,
            seed: 999,
        };
        let forest = RandomForest::train(&samples, &cfg).expect("train deep forest");
        let bytes = forest.save_bytes();
        assert!(bytes.len() <= MAX_MODEL_BYTES);
        let loaded = RandomForest::load_bytes(&bytes).expect("deep forest must round-trip");
        assert_eq!(forest, loaded);
    }

    #[test]
    fn stratified_kfold_handles_small_per_category_and_unknowns() {
        let cfg = OracleConfig {
            n_trees: 8,
            max_depth: 8,
            min_samples_split: 2,
            max_features: 8,
            seed: 123,
        };
        for per_cat in [1usize, 2usize] {
            let corpus = generate_synthetic_corpus(per_cat, 55);
            let metrics = evaluate_kfold(&corpus, &cfg, 5).expect("small per_category CV succeeds");
            assert_eq!(metrics.fold_accuracies.len(), 5);
            assert_eq!(metrics.total_samples, per_cat * NUM_CLASSES);
        }

        // Mostly Unknown samples: only 2 concrete samples cannot satisfy 5 folds.
        let mut mixed = generate_synthetic_corpus(1, 77);
        mixed.truncate(2);
        for i in 0..10 {
            mixed.push(DiagnosticSample {
                phase: "unknown".to_string(),
                error_code: "E9999".to_string(),
                message: format!("unknown error {i}"),
                source_line: "let x = 0;".to_string(),
                line_number: i + 1,
                category: ErrorCategory::Unknown,
            });
        }
        assert!(matches!(
            evaluate_kfold(&mixed, &cfg, 5),
            Err(OracleError::InvalidFoldCount)
        ));

        // All Unknown samples -> EmptyDataset.
        let only_unknown = &mixed[2..];
        assert!(matches!(
            evaluate_kfold(only_unknown, &cfg, 2),
            Err(OracleError::EmptyDataset)
        ));
    }

    #[test]
    fn large_finite_and_tiny_distinct_f32_split_cleanly() {
        let mut x_lo = [0.0_f32; FEATURE_DIM];
        let mut x_hi = [0.0_f32; FEATURE_DIM];
        x_lo[0] = 2.0e38_f32;
        x_hi[0] = 3.0e38_f32;
        let samples = vec![
            (x_lo, ErrorCategory::TypeMismatch),
            (x_lo, ErrorCategory::TypeMismatch),
            (x_hi, ErrorCategory::RuntimeDivisionByZero),
            (x_hi, ErrorCategory::RuntimeDivisionByZero),
        ];
        let cfg = OracleConfig {
            n_trees: 8,
            max_depth: 4,
            min_samples_split: 2,
            max_features: FEATURE_DIM,
            seed: 42,
        };
        let forest = RandomForest::train(&samples, &cfg).expect("train large f32");
        assert_eq!(forest.predict(&x_lo).0, ErrorCategory::TypeMismatch);
        assert_eq!(
            forest.predict(&x_hi).0,
            ErrorCategory::RuntimeDivisionByZero
        );

        // Tiny distinct values (< f32::EPSILON apart).
        let mut t_lo = [0.0_f32; FEATURE_DIM];
        let mut t_hi = [0.0_f32; FEATURE_DIM];
        t_lo[0] = 1.0e-10_f32;
        t_hi[0] = 2.0e-10_f32;
        let tiny_samples = vec![
            (t_lo, ErrorCategory::EffectUnhandled),
            (t_lo, ErrorCategory::EffectUnhandled),
            (t_hi, ErrorCategory::WasmMemoryOutOfBounds),
            (t_hi, ErrorCategory::WasmMemoryOutOfBounds),
        ];
        let tiny_forest = RandomForest::train(&tiny_samples, &cfg).expect("train tiny f32");
        assert_eq!(tiny_forest.predict(&t_lo).0, ErrorCategory::EffectUnhandled);
        assert_eq!(
            tiny_forest.predict(&t_hi).0,
            ErrorCategory::WasmMemoryOutOfBounds
        );
    }

    #[test]
    fn multibyte_utf8_straddling_max_input_bytes_never_panics() {
        // Place a 4-byte emoji right across MAX_INPUT_BYTES for all 3 non-zero alignments.
        for pad in 1..=3usize {
            let mut s = "x".repeat(MAX_INPUT_BYTES - pad);
            s.push_str("🦀🦀🦀🦀");
            let f = ErrorFeatures::extract(&s, &s, &s, &s, 42);
            assert_eq!(f.len(), FEATURE_DIM);
            assert!(f.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn adjacent_one_ulp_normals_subnormals_and_line_numbers_split_cleanly() {
        let cfg = OracleConfig {
            n_trees: 8,
            max_depth: 4,
            min_samples_split: 2,
            max_features: FEATURE_DIM,
            seed: 42,
        };

        // (a) 1-ULP adjacent normals (0x3f80_0001 vs 0x3f80_0002) and subnormals (1 vs 2).
        for (lo, hi) in [
            (f32::from_bits(0x3f80_0001), f32::from_bits(0x3f80_0002)),
            (f32::from_bits(1), f32::from_bits(2)),
        ] {
            let mut x_lo = [0.0_f32; FEATURE_DIM];
            let mut x_hi = [0.0_f32; FEATURE_DIM];
            x_lo[0] = lo;
            x_hi[0] = hi;
            let samples = vec![
                (x_lo, ErrorCategory::TypeMismatch),
                (x_lo, ErrorCategory::TypeMismatch),
                (x_hi, ErrorCategory::RuntimeDivisionByZero),
                (x_hi, ErrorCategory::RuntimeDivisionByZero),
            ];
            let forest = RandomForest::train(&samples, &cfg).expect("train 1-ULP pair");
            assert_eq!(forest.predict(&x_lo).0, ErrorCategory::TypeMismatch);
            assert_eq!(
                forest.predict(&x_hi).0,
                ErrorCategory::RuntimeDivisionByZero
            );
        }

        // (b) 2-feature dataset: feature 0 has 1-ULP pair, feature 1 has (0.0, 1.0) — must not collapse.
        let mut a = [0.0_f32; FEATURE_DIM];
        let mut b = [0.0_f32; FEATURE_DIM];
        a[0] = f32::from_bits(0x3f80_0001);
        a[1] = 0.0;
        b[0] = f32::from_bits(0x3f80_0002);
        b[1] = 1.0;
        let two_feat = vec![
            (a, ErrorCategory::EffectUnhandled),
            (a, ErrorCategory::EffectUnhandled),
            (b, ErrorCategory::WasmMemoryOutOfBounds),
            (b, ErrorCategory::WasmMemoryOutOfBounds),
        ];
        let forest2 = RandomForest::train(&two_feat, &cfg).expect("train 2-feature 1-ULP");
        assert_eq!(forest2.predict(&a).0, ErrorCategory::EffectUnhandled);
        assert_eq!(forest2.predict(&b).0, ErrorCategory::WasmMemoryOutOfBounds);

        // (c) Real ErrorFeatures::extract on line_number = 28990 vs 28991.
        let s1 = DiagnosticSample {
            phase: "typecheck".to_string(),
            error_code: "E0201".to_string(),
            message: "type mismatch".to_string(),
            source_line: "let x = 1;".to_string(),
            line_number: 28_990,
            category: ErrorCategory::TypeMismatch,
        };
        let s2 = DiagnosticSample {
            phase: "typecheck".to_string(),
            error_code: "E0201".to_string(),
            message: "type mismatch".to_string(),
            source_line: "let x = 1;".to_string(),
            line_number: 28_991,
            category: ErrorCategory::FunctionReturnMismatch,
        };
        let line_corpus = vec![s1.clone(), s1.clone(), s2.clone(), s2.clone()];
        let oracle = Oracle::train(&line_corpus, &cfg).expect("train line_number pair");
        assert_eq!(
            oracle
                .classify(
                    &s1.phase,
                    &s1.error_code,
                    &s1.message,
                    &s1.source_line,
                    s1.line_number
                )
                .0,
            ErrorCategory::TypeMismatch
        );
        assert_eq!(
            oracle
                .classify(
                    &s2.phase,
                    &s2.error_code,
                    &s2.message,
                    &s2.source_line,
                    s2.line_number
                )
                .0,
            ErrorCategory::FunctionReturnMismatch
        );
    }
}
