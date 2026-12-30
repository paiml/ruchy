//! Error types for `ruchy-lower`.

use std::fmt;

/// Errors produced when parsing a `lower` action, validating a Stage 1
/// algebraic witness, or verifying Stage 2 numerical error bounds.
#[derive(Debug, Clone, PartialEq)]
pub enum LowerError {
    /// Action string does not match `lower <fn_name> <loop_index> <target>`.
    MalformedAction(String),
    /// Function identifier is empty, too long, or contains invalid characters.
    InvalidIdentifier(String),
    /// Loop index is not a canonical non-negative integer or exceeds the limit.
    InvalidLoopIndex(String),
    /// Kernel lowering target name is not recognized.
    UnknownTarget(String),
    /// Stage 1 witness has an invalid or empty obligation identifier.
    InvalidObligationId(String),
    /// Stage 1 witness has an invalid or empty Lean theorem identifier.
    InvalidLeanTheorem(String),
    /// Stage 1 witness IR SHA-256 digest is not 64 lowercase hex characters.
    InvalidIrSha256(String),
    /// Stage 1 witness IR SHA-256 does not match the expected candidate IR digest.
    IrSha256Mismatch { expected: String, actual: String },
    /// Stage 1 Lean verification did not exit with status zero.
    LeanExitNonZero,
    /// Stage 1 Lean proof contains one or more `sorry` placeholders.
    ContainsSorry,
    /// Stage 1 witness target does not match the requested `LowerAction` target.
    TargetMismatch {
        expected: &'static str,
        actual: &'static str,
    },
    /// `AxiomBound` has a negative or non-finite `max_abs_err`.
    InvalidBound(String),
    /// Stage 2 slice precision (`f32` vs `f64`) does not match `LowerTarget`.
    PrecisionMismatch {
        target: &'static str,
        expected: &'static str,
        actual: &'static str,
    },
    /// Stage 2 verification received empty slices (vacuous verification rejected).
    EmptyOutput,
    /// Stage 2 reference and candidate slices have different lengths.
    LengthMismatch { expected: usize, actual: usize },
    /// Stage 2 encountered a `NaN` or `Inf` when `allow_non_finite` is false.
    NonFiniteValue {
        index: usize,
        reference: f64,
        candidate: f64,
    },
    /// Stage 2 encountered mismatched non-finite values even with `allow_non_finite`.
    NonFiniteMismatch {
        index: usize,
        reference: f64,
        candidate: f64,
    },
    /// Stage 2 observed ULP distance exceeded `AxiomBound::max_ulp`.
    UlpExceeded {
        index: usize,
        observed: u64,
        bound: u32,
    },
    /// Stage 2 observed absolute error exceeded `AxiomBound::max_abs_err`.
    AbsErrExceeded {
        index: usize,
        observed: f64,
        bound: f64,
    },
}

impl fmt::Display for LowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MalformedAction(msg) => write!(f, "malformed lower action: {msg}"),
            Self::InvalidIdentifier(name) => write!(f, "invalid function identifier: {name:?}"),
            Self::InvalidLoopIndex(raw) => write!(f, "invalid loop index: {raw:?}"),
            Self::UnknownTarget(raw) => write!(f, "unknown lower target: {raw:?}"),
            Self::InvalidObligationId(id) => write!(f, "invalid obligation id: {id:?}"),
            Self::InvalidLeanTheorem(name) => write!(f, "invalid Lean theorem name: {name:?}"),
            Self::InvalidIrSha256(hash) => {
                write!(f, "invalid IR SHA-256 (expected 64 lowercase hex): {hash:?}")
            }
            Self::IrSha256Mismatch { expected, actual } => {
                write!(
                    f,
                    "witness IR SHA-256 mismatch: expected {expected}, witness proves {actual}"
                )
            }
            Self::LeanExitNonZero => write!(f, "Lean verification exited with non-zero status"),
            Self::ContainsSorry => write!(f, "Lean proof is incomplete (contains sorry)"),
            Self::TargetMismatch { expected, actual } => {
                write!(
                    f,
                    "witness target mismatch: action expects {expected}, witness proves {actual}"
                )
            }
            Self::InvalidBound(msg) => write!(f, "invalid axiom bound: {msg}"),
            Self::PrecisionMismatch {
                target,
                expected,
                actual,
            } => write!(
                f,
                "precision mismatch for target {target}: expected {expected}, got {actual}"
            ),
            Self::EmptyOutput => {
                write!(f, "empty output slice cannot satisfy Stage 2 verification")
            }
            Self::LengthMismatch { expected, actual } => {
                write!(
                    f,
                    "output length mismatch: reference has {expected}, candidate has {actual}"
                )
            }
            Self::NonFiniteValue {
                index,
                reference,
                candidate,
            } => write!(
                f,
                "non-finite value at index {index}: reference={reference}, candidate={candidate}"
            ),
            Self::NonFiniteMismatch {
                index,
                reference,
                candidate,
            } => write!(
                f,
                "non-finite mismatch at index {index}: reference={reference}, candidate={candidate}"
            ),
            Self::UlpExceeded {
                index,
                observed,
                bound,
            } => write!(
                f,
                "ULP bound exceeded at index {index}: observed {observed} > bound {bound}"
            ),
            Self::AbsErrExceeded {
                index,
                observed,
                bound,
            } => write!(
                f,
                "max absolute error exceeded at index {index}: observed {observed:e} > bound {bound:e}"
            ),
        }
    }
}

impl std::error::Error for LowerError {}
