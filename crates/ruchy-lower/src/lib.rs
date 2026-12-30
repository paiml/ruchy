//! Zero-dependency terminal `lower` self-play action parser and two-stage
//! proof contract judge for Ruchy.
//!
//! Implements:
//! - Deterministic `lower <fn_name> <loop_index> <target>` action parsing and
//!   formatting across the 9 verified kernel targets (`LowerTarget`).
//! - Stage 1 (Algebraic/Index Witness): `AlgebraicWitness` bound to a verified
//!   Lean 4 receipt (`obligation_id`, `lean_theorem`, strict 64-lowercase-hex
//!   `ir_sha256`, `lean_exit_zero: true`, `zero_sorry: true`).
//! - Stage 2 (Runtime ULP & Max-Abs-Error Verification): exact IEEE-754 ULP
//!   distance and max-abs-error verification against `AxiomBound`.
//! - `LowerJudge`: fail-closed two-stage verifier gating acceptance of a
//!   `lower` rewrite.

#![forbid(unsafe_code)]

mod action;
mod error;
mod judge;
mod numeric;
mod witness;

pub use action::{parse_action, LowerAction, LowerTarget, MAX_IDENT_LEN, MAX_LOOP_INDEX};
pub use error::LowerError;
pub use judge::LowerJudge;
pub use numeric::{
    ulp_distance_f32, ulp_distance_f64, verify_f32, verify_f64, AxiomBound, NumericSlice,
    NumericVerdict,
};
pub use witness::{
    AlgebraicWitness, LeanReceipt, VerifiedLeanProof, MAX_LEAN_THEOREM_LEN, MAX_OBLIGATION_ID_LEN,
};

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const OTHER_SHA256: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    fn valid_receipt(target: LowerTarget) -> LeanReceipt {
        LeanReceipt::new_for_test(
            format!("ob.{}.0", target.as_str()),
            format!("Ruchy.Lower.{}_equiv", target.as_str()),
            VALID_SHA256,
            true,
            true,
            target,
        )
    }

    fn valid_witness(target: LowerTarget) -> AlgebraicWitness {
        AlgebraicWitness::verify_receipt(&valid_receipt(target), VerifiedLeanProof::seal_for_test())
            .expect("valid receipt")
    }

    // -------------------------------------------------------------------------
    // Action parsing & Display roundtrip tests
    // -------------------------------------------------------------------------

    #[test]
    fn action_parse_display_roundtrip_all_targets() {
        for (idx, &target) in LowerTarget::ALL.iter().enumerate() {
            let text = format!("lower kernel_fn_{idx} {idx} {}", target.as_str());
            let parsed = parse_action(&text).expect("valid action");
            assert_eq!(parsed.fn_name, format!("kernel_fn_{idx}"));
            assert_eq!(parsed.loop_index, idx);
            assert_eq!(parsed.target, target);
            assert_eq!(parsed.to_string(), text);
            assert_eq!(text.parse::<LowerAction>(), Ok(parsed));
            assert!(target.default_axiom_bound().validate().is_ok());
            assert!(!target.default_axiom_bound().allow_non_finite);
        }
    }

    #[test]
    fn action_parse_accepts_boundary_loop_indices() {
        let a0 = parse_action("lower _f 0 dot_f64").expect("loop 0");
        assert_eq!(a0.loop_index, 0);
        assert_eq!(a0.to_string(), "lower _f 0 dot_f64");

        let max_text = format!("lower f {MAX_LOOP_INDEX} swiglu_f32");
        let amax = parse_action(&max_text).expect("max loop index");
        assert_eq!(amax.loop_index, MAX_LOOP_INDEX);
        assert_eq!(amax.to_string(), max_text);
    }

    #[test]
    fn malformed_action_strings_rejected() {
        let malformed = [
            "",
            "lower",
            "lower f",
            "lower f 0",
            "lower f 0 dot_f64 extra",
            " lower f 0 dot_f64",
            "lower f 0 dot_f64 ",
            "lower  f 0 dot_f64",
            "lower\tf 0 dot_f64",
            "lower f 0 dot_f64\n",
            "rewrite f 0 dot_f64",
            "LOWER f 0 dot_f64",
        ];
        for s in malformed {
            assert!(
                matches!(parse_action(s), Err(LowerError::MalformedAction(_))),
                "expected MalformedAction for {s:?}, got {:?}",
                parse_action(s)
            );
        }
    }

    #[test]
    fn invalid_identifiers_rejected() {
        let long_ident = "a".repeat(MAX_IDENT_LEN + 1);
        let bad_idents = ["", "0abc", "foo-bar", "foo.bar", "foo$bar", &long_ident];
        for ident in bad_idents {
            let s = format!("lower {ident} 0 dot_f64");
            let err = parse_action(&s).expect_err("must reject invalid ident");
            assert!(
                matches!(
                    err,
                    LowerError::InvalidIdentifier(_) | LowerError::MalformedAction(_)
                ),
                "unexpected error for {ident:?}: {err:?}"
            );
            assert!(matches!(
                LowerAction::new(ident, 0, LowerTarget::DotF64),
                Err(LowerError::InvalidIdentifier(_))
            ));
        }
    }

    #[test]
    fn invalid_loop_indices_and_unknown_targets_rejected() {
        let over_max = (MAX_LOOP_INDEX + 1).to_string();
        let bad_loops = ["-1", "+0", "00", "01", "abc", &over_max];
        for loop_idx in bad_loops {
            let s = format!("lower f {loop_idx} dot_f64");
            assert!(
                matches!(parse_action(&s), Err(LowerError::InvalidLoopIndex(_))),
                "expected InvalidLoopIndex for {s:?}"
            );
        }

        let bad_targets = ["dot_f16", "DOT_F64", "gemm", "matmul_f64", "axpy_f32"];
        for tgt in bad_targets {
            let s = format!("lower f 0 {tgt}");
            assert!(
                matches!(parse_action(&s), Err(LowerError::UnknownTarget(_))),
                "expected UnknownTarget for {s:?}"
            );
        }
    }

    // -------------------------------------------------------------------------
    // Stage 1 witness & falsification tests
    // -------------------------------------------------------------------------

    #[test]
    fn stage1_receipt_validation_and_getters() {
        let w = valid_witness(LowerTarget::DotF64);
        assert_eq!(w.obligation_id(), "ob.dot_f64.0");
        assert_eq!(w.lean_theorem(), "Ruchy.Lower.dot_f64_equiv");
        assert_eq!(w.ir_sha256(), VALID_SHA256);
        assert!(w.lean_exit_zero());
        assert!(w.zero_sorry());
        assert_eq!(w.target(), LowerTarget::DotF64);
    }

    #[test]
    fn falsification_forged_and_unverified_witnesses_rejected() {
        let judge = LowerJudge::new();
        let action = parse_action("lower dot 0 dot_f64").expect("valid action");
        let bound = LowerTarget::DotF64.default_axiom_bound();

        // 1. lean_exit_zero = false
        let mut r = valid_receipt(LowerTarget::DotF64);
        r.lean_exit_zero = false;
        assert_eq!(
            AlgebraicWitness::verify_receipt(&r, VerifiedLeanProof::seal_for_test()),
            Err(LowerError::LeanExitNonZero)
        );
        let forged = AlgebraicWitness::new_unverified_for_test(r);
        assert_eq!(
            judge.verify_f64(&action, &forged, VALID_SHA256, &[1.0], &[1.0], &bound),
            NumericVerdict::Fail(LowerError::LeanExitNonZero)
        );

        // 2. zero_sorry = false
        let mut r = valid_receipt(LowerTarget::DotF64);
        r.zero_sorry = false;
        assert_eq!(
            AlgebraicWitness::verify_receipt(&r, VerifiedLeanProof::seal_for_test()),
            Err(LowerError::ContainsSorry)
        );
        let forged = AlgebraicWitness::new_unverified_for_test(r);
        assert_eq!(
            judge.verify_f64(&action, &forged, VALID_SHA256, &[1.0], &[1.0], &bound),
            NumericVerdict::Fail(LowerError::ContainsSorry)
        );

        // 3. Invalid SHA-256 hashes (uppercase, short, long, non-hex)
        let bad_hashes = [
            VALID_SHA256.to_uppercase(),
            VALID_SHA256[..63].to_owned(),
            format!("{VALID_SHA256}0"),
            "g".repeat(64),
            String::new(),
        ];
        for bad_hash in bad_hashes {
            let mut r = valid_receipt(LowerTarget::DotF64);
            r.ir_sha256 = bad_hash;
            assert!(matches!(
                AlgebraicWitness::verify_receipt(&r, VerifiedLeanProof::seal_for_test()),
                Err(LowerError::InvalidIrSha256(_))
            ));
            let forged = AlgebraicWitness::new_unverified_for_test(r);
            assert!(matches!(
                judge.verify_f64(&action, &forged, VALID_SHA256, &[1.0], &[1.0], &bound),
                NumericVerdict::Fail(LowerError::InvalidIrSha256(_))
            ));
        }

        // 4. Invalid obligation_id (including path-traversal `..` and `/`) and lean_theorem (including bare `_`)
        for bad_ob in ["", "bad id", "bad\nid", "../..", "a/b", "ob..1"] {
            let mut r = valid_receipt(LowerTarget::DotF64);
            r.obligation_id = bad_ob.to_owned();
            assert!(
                matches!(
                    AlgebraicWitness::verify_receipt(&r, VerifiedLeanProof::seal_for_test()),
                    Err(LowerError::InvalidObligationId(_))
                ),
                "expected InvalidObligationId for {bad_ob:?}"
            );
        }
        for bad_thm in [
            "",
            "_",
            "_._",
            "Ruchy._",
            "Ruchy..thm",
            "1Bad.thm",
            ".leading",
            "trailing.",
        ] {
            let mut r = valid_receipt(LowerTarget::DotF64);
            r.lean_theorem = bad_thm.to_owned();
            assert!(
                matches!(
                    AlgebraicWitness::verify_receipt(&r, VerifiedLeanProof::seal_for_test()),
                    Err(LowerError::InvalidLeanTheorem(_))
                ),
                "expected InvalidLeanTheorem for {bad_thm:?}"
            );
        }

        // 5. Target replay mismatch: valid AxpyF64 witness used for DotF64 action
        let wrong_target_witness = valid_witness(LowerTarget::AxpyF64);
        assert_eq!(
            judge.verify_f64(
                &action,
                &wrong_target_witness,
                VALID_SHA256,
                &[1.0],
                &[1.0],
                &bound
            ),
            NumericVerdict::Fail(LowerError::TargetMismatch {
                expected: "dot_f64",
                actual: "axpy_f64",
            })
        );

        // 6. Cross-IR replay mismatch: valid DotF64 witness for IR A replayed against IR B
        let w = valid_witness(LowerTarget::DotF64);
        assert_eq!(
            judge.verify_f64(&action, &w, OTHER_SHA256, &[1.0], &[1.0], &bound),
            NumericVerdict::Fail(LowerError::IrSha256Mismatch {
                expected: OTHER_SHA256.to_owned(),
                actual: VALID_SHA256.to_owned(),
            })
        );
        assert!(matches!(
            judge.verify_f64(&action, &w, "not-a-sha256", &[1.0], &[1.0], &bound),
            NumericVerdict::Fail(LowerError::InvalidIrSha256(_))
        ));

        // 7. Struct-constructed invalid LowerAction rejected by judge
        let bad_action = LowerAction {
            fn_name: "not valid".to_owned(),
            loop_index: 0,
            target: LowerTarget::DotF64,
        };
        assert!(matches!(
            judge.verify_f64(&bad_action, &w, VALID_SHA256, &[1.0], &[1.0], &bound),
            NumericVerdict::Fail(LowerError::InvalidIdentifier(_))
        ));
    }

    // -------------------------------------------------------------------------
    // Stage 2 IEEE-754 ULP & max-abs-error tests
    // -------------------------------------------------------------------------

    #[test]
    fn exact_ulp_distance_signed_zero_subnormals_and_non_finite() {
        // Signed zero equivalence
        assert_eq!(ulp_distance_f64(0.0, -0.0), Some(0));
        assert_eq!(ulp_distance_f32(0.0, -0.0), Some(0));

        // Subnormal adjacency across zero
        let min_sub_f64 = f64::from_bits(1);
        assert_eq!(ulp_distance_f64(0.0, min_sub_f64), Some(1));
        assert_eq!(ulp_distance_f64(0.0, -min_sub_f64), Some(1));
        assert_eq!(ulp_distance_f64(-min_sub_f64, min_sub_f64), Some(2));

        let min_sub_f32 = f32::from_bits(1);
        assert_eq!(ulp_distance_f32(0.0, min_sub_f32), Some(1));
        assert_eq!(ulp_distance_f32(0.0, -min_sub_f32), Some(1));
        assert_eq!(ulp_distance_f32(-min_sub_f32, min_sub_f32), Some(2));

        // Exact step counting around 1.0
        let one_plus_3_f64 = f64::from_bits(1.0_f64.to_bits() + 3);
        assert_eq!(ulp_distance_f64(1.0, one_plus_3_f64), Some(3));
        let one_plus_5_f32 = f32::from_bits(1.0_f32.to_bits() + 5);
        assert_eq!(ulp_distance_f32(1.0, one_plus_5_f32), Some(5));

        // Non-finite returns None
        assert_eq!(ulp_distance_f64(f64::NAN, 0.0), None);
        assert_eq!(ulp_distance_f64(f64::INFINITY, f64::INFINITY), None);
        assert_eq!(ulp_distance_f32(f32::NAN, f32::NAN), None);
        assert_eq!(ulp_distance_f32(f32::NEG_INFINITY, 0.0), None);
    }

    #[test]
    fn falsification_nan_inf_ulp_abs_err_length_and_empty_rejected() {
        let bound = AxiomBound::new(2, 1e-6, false).expect("valid bound");

        // NaN and Inf rejected when allow_non_finite = false
        assert!(matches!(
            verify_f64(&[1.0, f64::NAN], &[1.0, f64::NAN], &bound),
            NumericVerdict::Fail(LowerError::NonFiniteValue { index: 1, .. })
        ));
        assert!(matches!(
            verify_f64(&[f64::INFINITY], &[f64::INFINITY], &bound),
            NumericVerdict::Fail(LowerError::NonFiniteValue { index: 0, .. })
        ));
        assert!(matches!(
            verify_f32(&[f32::NEG_INFINITY], &[f32::NEG_INFINITY], &bound),
            NumericVerdict::Fail(LowerError::NonFiniteValue { index: 0, .. })
        ));

        // allow_non_finite = true accepts identical non-finite, rejects mismatches
        let nf_bound = AxiomBound::new(2, 1e-6, true).expect("valid bound");
        assert!(verify_f64(
            &[f64::NAN, f64::INFINITY],
            &[f64::NAN, f64::INFINITY],
            &nf_bound
        )
        .is_pass());
        assert!(matches!(
            verify_f64(&[f64::INFINITY], &[f64::NEG_INFINITY], &nf_bound),
            NumericVerdict::Fail(LowerError::NonFiniteMismatch { index: 0, .. })
        ));
        assert!(matches!(
            verify_f32(&[f32::NAN], &[0.0], &nf_bound),
            NumericVerdict::Fail(LowerError::NonFiniteMismatch { index: 0, .. })
        ));

        // ULP > bound rejected
        let off_by_3 = f64::from_bits(1.0_f64.to_bits() + 3);
        assert_eq!(
            verify_f64(&[1.0], &[off_by_3], &bound),
            NumericVerdict::Fail(LowerError::UlpExceeded {
                index: 0,
                observed: 3,
                bound: 2,
            })
        );
        let off_by_3_f32 = f32::from_bits(1.0_f32.to_bits() + 3);
        assert_eq!(
            verify_f32(&[1.0], &[off_by_3_f32], &bound),
            NumericVerdict::Fail(LowerError::UlpExceeded {
                index: 0,
                observed: 3,
                bound: 2,
            })
        );

        // Abs err > bound rejected even when ULP == 1 (large magnitude)
        let big = 1e12_f64;
        let big_plus_1_ulp = f64::from_bits(big.to_bits() + 1);
        assert_eq!(ulp_distance_f64(big, big_plus_1_ulp), Some(1));
        assert!(matches!(
            verify_f64(&[big], &[big_plus_1_ulp], &bound),
            NumericVerdict::Fail(LowerError::AbsErrExceeded { index: 0, .. })
        ));

        // Length mismatch & empty output rejected
        assert_eq!(
            verify_f64(&[1.0, 2.0], &[1.0], &bound),
            NumericVerdict::Fail(LowerError::LengthMismatch {
                expected: 2,
                actual: 1,
            })
        );
        assert_eq!(
            verify_f32(&[], &[], &bound),
            NumericVerdict::Fail(LowerError::EmptyOutput)
        );

        // Invalid AxiomBound rejected
        assert!(matches!(
            AxiomBound::new(4, -1e-6, false),
            Err(LowerError::InvalidBound(_))
        ));
        assert!(matches!(
            AxiomBound::new(4, f64::NAN, false),
            Err(LowerError::InvalidBound(_))
        ));
        assert!(matches!(
            AxiomBound::new(4, f64::INFINITY, false),
            Err(LowerError::InvalidBound(_))
        ));
    }

    #[test]
    fn falsification_precision_mismatch_rejected() {
        let judge = LowerJudge::new();
        let action_f64 = parse_action("lower f 0 dot_f64").expect("valid");
        let w_f64 = valid_witness(LowerTarget::DotF64);
        assert_eq!(
            judge.verify_default(
                &action_f64,
                &w_f64,
                VALID_SHA256,
                NumericSlice::F32(&[1.0]),
                NumericSlice::F32(&[1.0]),
            ),
            NumericVerdict::Fail(LowerError::PrecisionMismatch {
                target: "dot_f64",
                expected: "f64",
                actual: "f32",
            })
        );

        let action_f32 = parse_action("lower g 1 softmax_f32").expect("valid");
        let w_f32 = valid_witness(LowerTarget::SoftmaxF32);
        assert_eq!(
            judge.verify_default(
                &action_f32,
                &w_f32,
                VALID_SHA256,
                NumericSlice::F32(&[0.5, 0.5]),
                NumericSlice::F64(&[0.5, 0.5]),
            ),
            NumericVerdict::Fail(LowerError::PrecisionMismatch {
                target: "softmax_f32",
                expected: "f32",
                actual: "f64",
            })
        );
    }

    // -------------------------------------------------------------------------
    // End-to-end valid kernel roundtrips (dot, axpy, rmsnorm, softmax)
    // -------------------------------------------------------------------------

    #[test]
    fn end_to_end_dot_f64_roundtrip_passes() {
        let judge = LowerJudge::new();
        let action = parse_action("lower dot_kernel 0 dot_f64").expect("valid action");
        let witness = valid_witness(LowerTarget::DotF64);

        let a = [1.25_f64, -2.5, 3.75, 0.5, 4.125, -1.75, 2.0, 0.25];
        let b = [0.5_f64, 1.5, -0.25, 2.0, 0.75, 3.25, -1.0, 4.0];

        // Scalar reference (left-to-right fold)
        let ref_dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
        // 4-lane accumulator candidate (simulating SIMD horizontal reduction)
        let mut acc = [0.0_f64; 4];
        for i in 0..a.len() {
            acc[i % 4] += a[i] * b[i];
        }
        let cand_dot = (acc[0] + acc[1]) + (acc[2] + acc[3]);

        let verdict = judge.verify_default(
            &action,
            &witness,
            VALID_SHA256,
            NumericSlice::F64(&[ref_dot]),
            NumericSlice::F64(&[cand_dot]),
        );
        assert!(verdict.is_pass(), "expected Pass, got {verdict:?}");
    }

    #[test]
    fn end_to_end_axpy_f64_roundtrip_passes() {
        let judge = LowerJudge::new();
        let action = parse_action("lower axpy_loop 2 axpy_f64").expect("valid action");
        let witness = valid_witness(LowerTarget::AxpyF64);

        let alpha = 2.5_f64;
        let x = [1.0_f64, -2.0, 3.5, 0.125, -0.0];
        let y = [0.5_f64, 4.0, -1.5, 2.25, 0.0];

        let reference: Vec<f64> = x
            .iter()
            .zip(y.iter())
            .map(|(&xi, &yi)| alpha * xi + yi)
            .collect();
        let candidate: Vec<f64> = x
            .iter()
            .zip(y.iter())
            .map(|(&xi, &yi)| xi.mul_add(alpha, yi))
            .collect();

        let verdict = judge.verify_default(
            &action,
            &witness,
            VALID_SHA256,
            NumericSlice::F64(&reference),
            NumericSlice::F64(&candidate),
        );
        assert!(verdict.is_pass(), "expected Pass, got {verdict:?}");
    }

    #[test]
    fn end_to_end_rmsnorm_f32_roundtrip_passes() {
        let judge = LowerJudge::new();
        let action = parse_action("lower layer_norm 0 rmsnorm_f32").expect("valid action");
        let witness = valid_witness(LowerTarget::RmsNormF32);

        let x = [1.0_f32, -2.0, 3.0, -4.0, 0.5, 1.5, -0.25, 2.25];
        let w = [1.0_f32, 0.9, 1.1, 0.95, 1.05, 1.0, 0.85, 1.2];
        let eps = 1e-5_f32;

        let mean_sq: f32 = x.iter().map(|&v| v * v).sum::<f32>() / (x.len() as f32);
        let inv_rms = 1.0_f32 / (mean_sq + eps).sqrt();
        let reference: Vec<f32> = x
            .iter()
            .zip(w.iter())
            .map(|(&xi, &wi)| xi * inv_rms * wi)
            .collect();

        // Candidate computes mean_sq in f64 then casts inv_rms back to f32
        let mean_sq_f64: f64 =
            x.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / (x.len() as f64);
        let inv_rms_cand = (1.0_f64 / (mean_sq_f64 + f64::from(eps)).sqrt()) as f32;
        let candidate: Vec<f32> = x
            .iter()
            .zip(w.iter())
            .map(|(&xi, &wi)| (xi * wi) * inv_rms_cand)
            .collect();

        let verdict = judge.verify_default(
            &action,
            &witness,
            VALID_SHA256,
            NumericSlice::F32(&reference),
            NumericSlice::F32(&candidate),
        );
        assert!(verdict.is_pass(), "expected Pass, got {verdict:?}");
    }

    #[test]
    fn end_to_end_softmax_f32_roundtrip_passes() {
        let judge = LowerJudge::new();
        let action = parse_action("lower attn_softmax 1 softmax_f32").expect("valid action");
        let witness = valid_witness(LowerTarget::SoftmaxF32);

        let logits = [-1.5_f32, 0.25, 2.0, -0.75, 1.25, 0.0];
        let max_v = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let exps: Vec<f32> = logits.iter().map(|&v| (v - max_v).exp()).collect();
        let sum: f32 = exps.iter().sum();
        let reference: Vec<f32> = exps.iter().map(|&e| e / sum).collect();

        let inv_sum = 1.0_f32 / sum;
        let candidate: Vec<f32> = exps.iter().map(|&e| e * inv_sum).collect();

        let verdict = judge.verify_default(
            &action,
            &witness,
            VALID_SHA256,
            NumericSlice::F32(&reference),
            NumericSlice::F32(&candidate),
        );
        assert!(verdict.is_pass(), "expected Pass, got {verdict:?}");
    }
}
