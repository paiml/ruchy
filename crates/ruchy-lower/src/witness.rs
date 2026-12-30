//! Stage 1 (Algebraic/Index Witness) verified Lean receipt binding.

use crate::action::LowerTarget;
use crate::error::LowerError;

/// Maximum length in bytes for an obligation identifier.
pub const MAX_OBLIGATION_ID_LEN: usize = 128;

/// Maximum length in bytes for a qualified Lean theorem name.
pub const MAX_LEAN_THEOREM_LEN: usize = 256;

/// Unverified Lean 4 verification receipt input to Stage 1 validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeanReceipt {
    pub obligation_id: String,
    pub lean_theorem: String,
    pub ir_sha256: String,
    pub lean_exit_zero: bool,
    pub zero_sorry: bool,
    pub target: LowerTarget,
}

/// Stage 1 algebraic/index equivalence witness bound to a verified Lean 4 receipt.
///
/// All fields are private so external callers cannot forge an unverified witness;
/// construction requires passing `AlgebraicWitness::verify_receipt`, and
/// `LowerJudge` re-validates every invariant before accepting a lowering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlgebraicWitness {
    obligation_id: String,
    lean_theorem: String,
    ir_sha256: String,
    lean_exit_zero: bool,
    zero_sorry: bool,
    target: LowerTarget,
}

impl AlgebraicWitness {
    /// Verifies a `LeanReceipt` and constructs a bound `AlgebraicWitness`.
    ///
    /// Fails closed unless:
    /// - `obligation_id` is a valid non-empty ASCII obligation identifier,
    /// - `lean_theorem` is a valid qualified Lean theorem name,
    /// - `ir_sha256` is strictly 64 lowercase hexadecimal characters,
    /// - `lean_exit_zero == true`, and
    /// - `zero_sorry == true`.
    pub fn verify_receipt(receipt: &LeanReceipt) -> Result<Self, LowerError> {
        let witness = Self {
            obligation_id: receipt.obligation_id.clone(),
            lean_theorem: receipt.lean_theorem.clone(),
            ir_sha256: receipt.ir_sha256.clone(),
            lean_exit_zero: receipt.lean_exit_zero,
            zero_sorry: receipt.zero_sorry,
            target: receipt.target,
        };
        witness.validate()?;
        Ok(witness)
    }

    /// Re-validates all Stage 1 invariants on this witness.
    pub(crate) fn validate(&self) -> Result<(), LowerError> {
        validate_obligation_id(&self.obligation_id)?;
        validate_lean_theorem(&self.lean_theorem)?;
        validate_sha256_hex(&self.ir_sha256)?;
        if !self.lean_exit_zero {
            return Err(LowerError::LeanExitNonZero);
        }
        if !self.zero_sorry {
            return Err(LowerError::ContainsSorry);
        }
        Ok(())
    }

    /// Internal constructor for falsification tests verifying that `LowerJudge`
    /// rejects tampered witnesses even if constructed directly inside the crate.
    #[cfg(test)]
    pub(crate) fn new_unverified_for_test(receipt: LeanReceipt) -> Self {
        Self {
            obligation_id: receipt.obligation_id,
            lean_theorem: receipt.lean_theorem,
            ir_sha256: receipt.ir_sha256,
            lean_exit_zero: receipt.lean_exit_zero,
            zero_sorry: receipt.zero_sorry,
            target: receipt.target,
        }
    }

    #[must_use]
    pub fn obligation_id(&self) -> &str {
        &self.obligation_id
    }

    #[must_use]
    pub fn lean_theorem(&self) -> &str {
        &self.lean_theorem
    }

    #[must_use]
    pub fn ir_sha256(&self) -> &str {
        &self.ir_sha256
    }

    #[must_use]
    pub const fn lean_exit_zero(&self) -> bool {
        self.lean_exit_zero
    }

    #[must_use]
    pub const fn zero_sorry(&self) -> bool {
        self.zero_sorry
    }

    #[must_use]
    pub const fn target(&self) -> LowerTarget {
        self.target
    }
}

fn validate_obligation_id(id: &str) -> Result<(), LowerError> {
    if id.is_empty() || id.len() > MAX_OBLIGATION_ID_LEN {
        return Err(LowerError::InvalidObligationId(id.to_owned()));
    }
    let valid = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':' | b'/'));
    if !valid {
        return Err(LowerError::InvalidObligationId(id.to_owned()));
    }
    Ok(())
}

fn is_valid_lean_segment(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    let head_ok = first.is_ascii_alphabetic() || first == b'_';
    let tail_ok = bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'\'');
    head_ok && tail_ok
}

fn validate_lean_theorem(name: &str) -> Result<(), LowerError> {
    if name.is_empty() || name.len() > MAX_LEAN_THEOREM_LEN {
        return Err(LowerError::InvalidLeanTheorem(name.to_owned()));
    }
    if !name.split('.').all(is_valid_lean_segment) {
        return Err(LowerError::InvalidLeanTheorem(name.to_owned()));
    }
    Ok(())
}

/// Enforces strict 64-character lowercase hexadecimal SHA-256 format.
pub(crate) fn validate_sha256_hex(hex: &str) -> Result<(), LowerError> {
    if hex.len() != 64 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(LowerError::InvalidIrSha256(hex.to_owned()));
    }
    Ok(())
}
