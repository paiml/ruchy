//! Two-stage proof contract judge for terminal `lower` self-play actions.

use crate::action::LowerAction;
use crate::error::LowerError;
use crate::numeric::{verify_f32, verify_f64, AxiomBound, NumericSlice, NumericVerdict};
use crate::witness::{validate_sha256_hex, AlgebraicWitness};

/// Verifies both Stage 1 (algebraic/index Lean witness bound to the target and
/// candidate IR SHA-256) and Stage 2 (runtime ULP & max-abs-error bounds)
/// before accepting a `lower` rewrite.
#[derive(Debug, Default, Clone, Copy)]
pub struct LowerJudge;

impl LowerJudge {
    /// Creates a new `LowerJudge`.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Runs the full two-stage verification contract for a `lower` rewrite.
    #[must_use]
    pub fn verify(
        &self,
        action: &LowerAction,
        witness: &AlgebraicWitness,
        expected_ir_sha256: &str,
        reference: NumericSlice<'_>,
        candidate: NumericSlice<'_>,
        bound: &AxiomBound,
    ) -> NumericVerdict {
        if let Err(e) = self.verify_stage1(action, witness, expected_ir_sha256) {
            return NumericVerdict::Fail(e);
        }

        match (action.target.is_f64(), reference, candidate) {
            (true, NumericSlice::F64(r), NumericSlice::F64(c)) => verify_f64(r, c, bound),
            (false, NumericSlice::F32(r), NumericSlice::F32(c)) => verify_f32(r, c, bound),
            (_, r, c) => {
                let actual = if r.precision_name() != action.target.precision_name() {
                    r.precision_name()
                } else {
                    c.precision_name()
                };
                NumericVerdict::Fail(LowerError::PrecisionMismatch {
                    target: action.target.as_str(),
                    expected: action.target.precision_name(),
                    actual,
                })
            }
        }
    }

    /// Runs Stage 1 (action + algebraic/index Lean witness + target + IR
    /// SHA-256 binding) validation only.
    pub fn verify_stage1(
        &self,
        action: &LowerAction,
        witness: &AlgebraicWitness,
        expected_ir_sha256: &str,
    ) -> Result<(), LowerError> {
        action.validate()?;
        validate_sha256_hex(expected_ir_sha256)?;
        witness.validate()?;
        if witness.target() != action.target {
            return Err(LowerError::TargetMismatch {
                expected: action.target.as_str(),
                actual: witness.target().as_str(),
            });
        }
        if witness.ir_sha256() != expected_ir_sha256 {
            return Err(LowerError::IrSha256Mismatch {
                expected: expected_ir_sha256.to_owned(),
                actual: witness.ir_sha256().to_owned(),
            });
        }
        Ok(())
    }

    /// Convenience wrapper for `f64` targets (`DotF64`, `AxpyF64`).
    #[must_use]
    pub fn verify_f64(
        &self,
        action: &LowerAction,
        witness: &AlgebraicWitness,
        expected_ir_sha256: &str,
        reference: &[f64],
        candidate: &[f64],
        bound: &AxiomBound,
    ) -> NumericVerdict {
        self.verify(
            action,
            witness,
            expected_ir_sha256,
            NumericSlice::F64(reference),
            NumericSlice::F64(candidate),
            bound,
        )
    }

    /// Convenience wrapper for `f32` targets.
    #[must_use]
    pub fn verify_f32(
        &self,
        action: &LowerAction,
        witness: &AlgebraicWitness,
        expected_ir_sha256: &str,
        reference: &[f32],
        candidate: &[f32],
        bound: &AxiomBound,
    ) -> NumericVerdict {
        self.verify(
            action,
            witness,
            expected_ir_sha256,
            NumericSlice::F32(reference),
            NumericSlice::F32(candidate),
            bound,
        )
    }

    /// Runs full two-stage verification using `action.target.default_axiom_bound()`.
    #[must_use]
    pub fn verify_default(
        &self,
        action: &LowerAction,
        witness: &AlgebraicWitness,
        expected_ir_sha256: &str,
        reference: NumericSlice<'_>,
        candidate: NumericSlice<'_>,
    ) -> NumericVerdict {
        let bound = action.target.default_axiom_bound();
        self.verify(
            action,
            witness,
            expected_ir_sha256,
            reference,
            candidate,
            &bound,
        )
    }
}
