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
    }
}
