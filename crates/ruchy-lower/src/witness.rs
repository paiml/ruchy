//! Stage 1 (Algebraic/Index Witness) sealed Lean 4 receipt binding.

use crate::action::LowerTarget;
use crate::error::LowerError;

/// Maximum length in bytes for an obligation identifier.
pub const MAX_OBLIGATION_ID_LEN: usize = 128;

/// Maximum length in bytes for a qualified Lean theorem name.
pub const MAX_LEAN_THEOREM_LEN: usize = 256;

/// Crate-internal capability token proving that a `LeanReceipt` was produced
/// by a trusted Lean 4 verification runner inside `ruchy-lower`.
///
/// External callers cannot construct this token; it seals
/// `AlgebraicWitness::verify_receipt` against self-attestation.
#[derive(Debug)]
pub struct VerifiedLeanProof {
    _sealed: (),
}

impl VerifiedLeanProof {
    /// Mints a `VerifiedLeanProof` token for crate-internal falsification and
    /// roundtrip tests.
    #[cfg(test)]
    pub(crate) const fn seal_for_test() -> Self {
        Self { _sealed: () }
    }
}

/// Lean 4 verification receipt input to Stage 1 validation.
///
/// Fields are `pub(crate)` so external callers cannot fabricate arbitrary
/// receipts with self-attested `lean_exit_zero`/`zero_sorry` flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeanReceipt {
    pub(crate) obligation_id: String,
    pub(crate) lean_theorem: String,
    pub(crate) ir_sha256: String,
    pub(crate) lean_exit_zero: bool,
    pub(crate) zero_sorry: bool,
    pub(crate) target: LowerTarget,
}

impl LeanReceipt {
    /// Constructs a `LeanReceipt` inside crate tests.
    #[cfg(test)]
    pub(crate) fn new_for_test(
        obligation_id: impl Into<String>,
        lean_theorem: impl Into<String>,
        ir_sha256: impl Into<String>,
        lean_exit_zero: bool,
        zero_sorry: bool,
        target: LowerTarget,
    ) -> Self {
        Self {
            obligation_id: obligation_id.into(),
            lean_theorem: lean_theorem.into(),
            ir_sha256: ir_sha256.into(),
            lean_exit_zero,
            zero_sorry,
            target,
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

/// Stage 1 algebraic/index equivalence witness bound to a verified Lean 4 receipt.
///
/// Trust boundary: all fields are private and `verify_receipt` requires a
/// crate-internal `VerifiedLeanProof` capability token, preventing external
/// callers from forging or self-attesting a witness. `LowerJudge` additionally
/// re-validates every invariant, including target and `ir_sha256` binding,
/// before accepting a lowering.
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
    /// Verifies a `LeanReceipt` authenticated by a crate-internal
    /// `VerifiedLeanProof` capability token and constructs a bound
    /// `AlgebraicWitness`.
    ///
    /// Fails closed unless:
    /// - `obligation_id` is a valid non-empty ASCII obligation identifier
    ///   without path-traversal sequences (`..` or `/`),
    /// - `lean_theorem` is a valid qualified Lean theorem name (rejecting bare
    ///   `_` placeholders),
    /// - `ir_sha256` is strictly 64 lowercase hexadecimal characters,
    /// - `lean_exit_zero == true`, and
    /// - `zero_sorry == true`.
    pub fn verify_receipt(
        receipt: &LeanReceipt,
        _proof: VerifiedLeanProof,
    ) -> Result<Self, LowerError> {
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
    if id.is_empty() || id.len() > MAX_OBLIGATION_ID_LEN || id.contains("..") {
        return Err(LowerError::InvalidObligationId(id.to_owned()));
    }
    let valid = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'));
    if !valid {
        return Err(LowerError::InvalidObligationId(id.to_owned()));
    }
    Ok(())
}

fn is_valid_lean_segment(segment: &str) -> bool {
    if segment == "_" {
        return false;
    }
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
