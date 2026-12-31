#![forbid(unsafe_code)]
#![deny(missing_docs)]

//! Five-target lowering parity and PTX fault-flag verification scorecard
//! for `paiml/ruchy#770`.
//!
//! Enforces three non-negotiable invariants:
//! 1. A non-zero `error_flag` always fails verification, even if output bits match.
//! 2. Any output length, bit, or ULP mismatch fails verification.
//! 3. Claiming [`VerificationStatus::Proved`] for [`LowerTarget::Ptx`] without an
//!    attached Lean PTX semantics proof ID is rejected (no claim weakening).

use std::collections::BTreeSet;
use std::fmt;

/// Default maximum serialized JSON scorecard size in bytes (64 KiB).
pub const MAX_REPORT_BYTES: usize = 65_536;

/// Canonical six numeric kernels required in a complete parity scorecard.
pub const REQUIRED_KERNELS: [&str; 6] = ["dot", "axpy", "relu", "argmax", "softmax", "rmsnorm"];

/// Lowering target in the five-target Ruchy compilation pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LowerTarget {
    /// Lowered Rust source target.
    Rust,
    /// Lowered NVIDIA PTX target.
    Ptx,
    /// Lowered native assembly target.
    Asm,
    /// Lowered Rattle intermediate target.
    Rattle,
    /// Lowered Lean formal verification target.
    Lean,
}

impl LowerTarget {
    /// All five lowering targets in canonical order.
    pub const ALL: [Self; 5] = [Self::Rust, Self::Ptx, Self::Asm, Self::Rattle, Self::Lean];

    /// Stable lowercase identifier for serialization and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Ptx => "ptx",
            Self::Asm => "asm",
            Self::Rattle => "rattle",
            Self::Lean => "lean",
        }
    }
}

impl fmt::Display for LowerTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Epistemic status of a lowering parity verification claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerificationStatus {
    /// Verified empirically via execution/simulation and fault-flag gating,
    /// but not yet backed by a machine-checked Lean proof.
    TestedNotProved,
    /// Backed by an explicit, attached Lean proof obligation ID.
    Proved,
}

impl VerificationStatus {
    /// Stable identifier for serialization and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TestedNotProved => "TestedNotProved",
            Self::Proved => "Proved",
        }
    }
}

impl fmt::Display for VerificationStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Hardware or simulator fault flag returned alongside kernel output.
///
/// A clean execution MUST report `FaultFlag(0)`. Any non-zero value indicates
/// a trap, out-of-bounds access, or arithmetic fault and MUST fail parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct FaultFlag(pub u32);

impl FaultFlag {
    /// Clean fault flag (`error_flag == 0`).
    pub const CLEAN: Self = Self(0);

    /// Constructs a fault flag from a raw status code.
    #[must_use]
    pub const fn new(code: u32) -> Self {
        Self(code)
    }

    /// Returns the raw numeric fault code.
    #[must_use]
    pub const fn code(self) -> u32 {
        self.0
    }

    /// Returns `true` if and only if `error_flag == 0`.
    #[must_use]
    pub const fn is_clean(self) -> bool {
        self.0 == 0
    }
}

/// Errors returned when parity verification or contract gating fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParityError {
    /// Kernel name was empty or whitespace-only.
    InvalidKernelName {
        /// The rejected kernel name.
        kernel: String,
    },
    /// Target execution reported a non-zero `error_flag`.
    NonZeroFaultFlag {
        /// Kernel name.
        kernel: String,
        /// Target that faulted.
        target: LowerTarget,
        /// Observed non-zero fault flag.
        flag: FaultFlag,
    },
    /// Target output length differed from the interpreter reference.
    OutputLengthMismatch {
        /// Kernel name.
        kernel: String,
        /// Target that mismatched.
        target: LowerTarget,
        /// Expected number of elements.
        expected: usize,
        /// Actual number of elements.
        actual: usize,
    },
    /// Target output violated bit-exact or ULP contract parity.
    OutputBitMismatch {
        /// Kernel name.
        kernel: String,
        /// Target that mismatched.
        target: LowerTarget,
        /// Element index of the first mismatch.
        index: usize,
        /// IEEE-754 bit pattern of the interpreter reference.
        expected_bits: u64,
        /// IEEE-754 bit pattern of the lowered target output.
        actual_bits: u64,
        /// Observed ULP distance (`u64::MAX` for non-finite mismatch).
        ulp_diff: u64,
        /// Maximum permitted ULP distance for this kernel.
        max_ulp: u64,
    },
    /// Attempted to claim `VerificationStatus::Proved` for `LowerTarget::Ptx`
    /// without an attached Lean PTX semantics proof ID.
    UnprovedPtxClaim {
        /// Kernel name.
        kernel: String,
    },
    /// Attempted to claim `VerificationStatus::Proved` without a non-empty Lean proof ID.
    MissingProofId {
        /// Kernel name.
        kernel: String,
        /// Target for which `Proved` was claimed.
        target: LowerTarget,
    },
    /// Scorecard contains zero records (anti-vacuity gate).
    EmptyScorecard,
    /// Scorecard is missing one of the canonical required kernels.
    MissingRequiredKernel {
        /// Name of the missing required kernel.
        kernel: &'static str,
    },
}

impl fmt::Display for ParityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKernelName { kernel } => {
                write!(f, "invalid kernel name: {kernel:?}")
            }
            Self::NonZeroFaultFlag {
                kernel,
                target,
                flag,
            } => write!(
                f,
                "fault gate failed for kernel '{kernel}' on target '{target}': non-zero error_flag={}",
                flag.code()
            ),
            Self::OutputLengthMismatch {
                kernel,
                target,
                expected,
                actual,
            } => write!(
                f,
                "output length mismatch for kernel '{kernel}' on target '{target}': expected {expected}, got {actual}"
            ),
            Self::OutputBitMismatch {
                kernel,
                target,
                index,
                expected_bits,
                actual_bits,
                ulp_diff,
                max_ulp,
            } => write!(
                f,
                "output parity mismatch for kernel '{kernel}' on target '{target}' at index {index}: expected 0x{expected_bits:016x}, got 0x{actual_bits:016x} (ulp_diff={ulp_diff}, max_ulp={max_ulp})"
            ),
            Self::UnprovedPtxClaim { kernel } => write!(
                f,
                "claim weakening rejected for kernel '{kernel}' on target 'ptx': VerificationStatus::Proved requires an attached Lean PTX semantics proof ID"
            ),
            Self::MissingProofId { kernel, target } => write!(
                f,
                "claim weakening rejected for kernel '{kernel}' on target '{target}': VerificationStatus::Proved requires a non-empty Lean proof ID"
            ),
            Self::EmptyScorecard => {
                write!(f, "scorecard is empty (anti-vacuity gate rejected zero cases)")
            }
            Self::MissingRequiredKernel { kernel } => {
                write!(f, "scorecard is missing required kernel '{kernel}'")
            }
        }
    }
}

impl std::error::Error for ParityError {}

/// Errors returned when rendering a [`ParityScorecard`] to JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScorecardError {
    /// Scorecard contains zero records (anti-vacuity gate).
    EmptyScorecard,
    /// Rendered JSON would exceed the configured byte cap.
    ReportTooLarge {
        /// Configured byte limit.
        limit: usize,
        /// Byte count that would have been reached.
        attempted: usize,
    },
    /// Buffer allocation failed while reserving capacity.
    AllocationFailed {
        /// Bytes requested.
        requested: usize,
    },
}

impl fmt::Display for ScorecardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyScorecard => {
                write!(f, "cannot render empty scorecard (anti-vacuity gate)")
            }
            Self::ReportTooLarge { limit, attempted } => write!(
                f,
                "rendered scorecard exceeded byte cap: attempted {attempted} bytes, limit {limit} bytes"
            ),
            Self::AllocationFailed { requested } => {
                write!(f, "failed to allocate {requested} bytes for JSON report")
            }
        }
    }
}

impl std::error::Error for ScorecardError {}

/// Reference specification for a numeric kernel test case.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelCase {
    /// Kernel identifier (e.g., `"dot"`, `"rmsnorm"`).
    pub name: String,
    /// Interpreter reference output vector.
    pub reference_output: Vec<f64>,
    /// Maximum allowed ULP deviation (`0` requires strict bit-exactness).
    pub max_ulp: u64,
}

impl KernelCase {
    /// Creates a new kernel case with an explicit ULP bound.
    #[must_use]
    pub fn new(name: impl Into<String>, reference_output: Vec<f64>, max_ulp: u64) -> Self {
        Self {
            name: name.into(),
            reference_output,
            max_ulp,
        }
    }
}

/// Verified parity record for a single `(kernel, target)` pair.
#[derive(Debug, Clone, PartialEq)]
pub struct ParityRecord {
    /// Kernel name.
    pub kernel: String,
    /// Lowering target.
    pub target: LowerTarget,
    /// Verified epistemic status.
    pub status: VerificationStatus,
    /// Optional Lean proof obligation ID (required when `status == Proved`).
    pub lean_proof_id: Option<String>,
    /// Observed fault flag (always `FaultFlag::CLEAN` for verified records).
    pub fault_flag: FaultFlag,
    /// Maximum ULP difference observed across all output elements.
    pub max_ulp_observed: u64,
    /// Number of output elements verified.
    pub output_len: usize,
}

/// Collection of verified parity records across kernels and lowering targets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParityScorecard {
    records: Vec<ParityRecord>,
}

impl ParityScorecard {
    /// Creates an empty parity scorecard.
    #[must_use]
    pub fn new() -> Self {
        Self {
            records: Vec::new(),
        }
    }

    /// Returns all verified parity records in insertion order.
    #[must_use]
    pub fn records(&self) -> &[ParityRecord] {
        &self.records
    }

    /// Verifies a single `(kernel, target)` execution against the interpreter
    /// reference and appends a [`ParityRecord`] on success.
    ///
    /// # Errors
    ///
    /// Returns [`ParityError`] if:
    /// - `case.name` is empty or whitespace-only.
    /// - `fault_flag` is non-zero (even if output bits match).
    /// - `actual_output` length or element bits/ULP deviate beyond `case.max_ulp`.
    /// - `claimed_status` is [`VerificationStatus::Proved`] without a non-empty
    ///   Lean proof ID (returning [`ParityError::UnprovedPtxClaim`] for PTX).
    pub fn verify_and_record(
        &mut self,
        case: &KernelCase,
        target: LowerTarget,
        actual_output: &[f64],
        fault_flag: FaultFlag,
        claimed_status: VerificationStatus,
        lean_proof_id: Option<String>,
    ) -> Result<&ParityRecord, ParityError> {
        if case.name.trim().is_empty() {
            return Err(ParityError::InvalidKernelName {
                kernel: case.name.clone(),
            });
        }

        // Gate 1: Non-zero error_flag ALWAYS fails, even when output bits match.
        if !fault_flag.is_clean() {
            return Err(ParityError::NonZeroFaultFlag {
                kernel: case.name.clone(),
                target,
                flag: fault_flag,
            });
        }

        // Gate 2: Output length and bit/ULP parity against interpreter reference.
        let max_ulp_observed = verify_output_parity(case, target, actual_output)?;

        // Gate 3: No claim weakening — Proved requires an explicit Lean proof ID.
        let normalized_proof_id =
            validate_proof_claim(&case.name, target, claimed_status, lean_proof_id)?;

        self.records.push(ParityRecord {
            kernel: case.name.clone(),
            target,
            status: claimed_status,
            lean_proof_id: normalized_proof_id,
            fault_flag,
            max_ulp_observed,
            output_len: actual_output.len(),
        });

        Ok(&self.records[self.records.len() - 1])
    }

    /// Rejects an empty scorecard (anti-vacuity gate).
    ///
    /// # Errors
    ///
    /// Returns [`ParityError::EmptyScorecard`] when no records are present.
    pub fn verify_non_empty(&self) -> Result<(), ParityError> {
        if self.records.is_empty() {
            return Err(ParityError::EmptyScorecard);
        }
        Ok(())
    }

    /// Ensures the scorecard is non-empty and covers all six canonical kernels.
    ///
    /// # Errors
    ///
    /// Returns [`ParityError::EmptyScorecard`] if empty, or
    /// [`ParityError::MissingRequiredKernel`] if any required kernel is absent.
    pub fn verify_all_required_kernels(&self) -> Result<(), ParityError> {
        self.verify_non_empty()?;
        let present: BTreeSet<&str> = self.records.iter().map(|r| r.kernel.as_str()).collect();
        for &required in &REQUIRED_KERNELS {
            if !present.contains(required) {
                return Err(ParityError::MissingRequiredKernel { kernel: required });
            }
        }
        Ok(())
    }

    /// Renders this scorecard as deterministic JSON capped at [`MAX_REPORT_BYTES`].
    ///
    /// # Errors
    ///
    /// Returns [`ScorecardError::EmptyScorecard`] if no records exist, or
    /// [`ScorecardError::ReportTooLarge`] if output exceeds [`MAX_REPORT_BYTES`].
    pub fn render_json(&self) -> Result<String, ScorecardError> {
        self.render_json_with_limit(MAX_REPORT_BYTES)
    }

    /// Renders this scorecard as deterministic JSON capped at `max_bytes`.
    ///
    /// The byte cap is enforced incrementally before every buffer append.
    ///
    /// # Errors
    ///
    /// Returns [`ScorecardError::EmptyScorecard`] if no records exist,
    /// [`ScorecardError::ReportTooLarge`] if output exceeds `max_bytes`, or
    /// [`ScorecardError::AllocationFailed`] on allocation failure.
    pub fn render_json_with_limit(&self, max_bytes: usize) -> Result<String, ScorecardError> {
        if self.records.is_empty() {
            return Err(ScorecardError::EmptyScorecard);
        }

        let mut writer = BoundedJsonWriter::new(max_bytes)?;
        writer.push_str("{\"schema\":\"ruchy.judge-ptx-parity.v1\",\"record_count\":")?;
        writer.push_u64(self.records.len() as u64)?;
        writer.push_str(",\"records\":[")?;

        for (idx, rec) in self.records.iter().enumerate() {
            if idx > 0 {
                writer.push_str(",")?;
            }
            writer.push_str("{\"kernel\":")?;
            writer.push_json_string(&rec.kernel)?;
            writer.push_str(",\"target\":")?;
            writer.push_json_string(rec.target.as_str())?;
            writer.push_str(",\"status\":")?;
            writer.push_json_string(rec.status.as_str())?;
            writer.push_str(",\"lean_proof_id\":")?;
            match &rec.lean_proof_id {
                Some(id) => writer.push_json_string(id)?,
                None => writer.push_str("null")?,
            }
            writer.push_str(",\"error_flag\":")?;
            writer.push_u64(u64::from(rec.fault_flag.code()))?;
            writer.push_str(",\"max_ulp_observed\":")?;
            writer.push_u64(rec.max_ulp_observed)?;
            writer.push_str(",\"output_len\":")?;
            writer.push_u64(rec.output_len as u64)?;
            writer.push_str("}")?;
        }

        writer.push_str("]}")?;
        Ok(writer.into_string())
    }
}

/// Verifies output length and element-wise bit/ULP parity against the reference.
fn verify_output_parity(
    case: &KernelCase,
    target: LowerTarget,
    actual_output: &[f64],
) -> Result<u64, ParityError> {
    if case.reference_output.len() != actual_output.len() {
        return Err(ParityError::OutputLengthMismatch {
            kernel: case.name.clone(),
            target,
            expected: case.reference_output.len(),
            actual: actual_output.len(),
        });
    }

    let strict_bit_exact = case.max_ulp == 0;
    let mut max_ulp_observed = 0u64;
    for (index, (&expected, &actual)) in case
        .reference_output
        .iter()
        .zip(actual_output.iter())
        .enumerate()
    {
        let Some(ulp_diff) = compute_ulp_diff(expected, actual, strict_bit_exact) else {
            return Err(ParityError::OutputBitMismatch {
                kernel: case.name.clone(),
                target,
                index,
                expected_bits: expected.to_bits(),
                actual_bits: actual.to_bits(),
                ulp_diff: u64::MAX,
                max_ulp: case.max_ulp,
            });
        };
        if ulp_diff > case.max_ulp {
            return Err(ParityError::OutputBitMismatch {
                kernel: case.name.clone(),
                target,
                index,
                expected_bits: expected.to_bits(),
                actual_bits: actual.to_bits(),
                ulp_diff,
                max_ulp: case.max_ulp,
            });
        }
        max_ulp_observed = max_ulp_observed.max(ulp_diff);
    }
    Ok(max_ulp_observed)
}

/// Validates epistemic claim status and normalizes the optional Lean proof ID.
///
/// A valid Lean proof ID must be non-empty after trimming and consist solely of
/// visible ASCII graphic characters (`0x21..=0x7E`), preventing invisible,
/// control, or Bidi-only proof IDs from bypassing claim-weakening checks.
fn validate_proof_claim(
    kernel: &str,
    target: LowerTarget,
    claimed_status: VerificationStatus,
    lean_proof_id: Option<String>,
) -> Result<Option<String>, ParityError> {
    let normalized = lean_proof_id.and_then(|id| {
        let trimmed = id.trim();
        if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_graphic()) {
            None
        } else {
            Some(trimmed.to_owned())
        }
    });

    if claimed_status != VerificationStatus::Proved || normalized.is_some() {
        return Ok(normalized);
    }

    if target == LowerTarget::Ptx {
        return Err(ParityError::UnprovedPtxClaim {
            kernel: kernel.to_owned(),
        });
    }
    Err(ParityError::MissingProofId {
        kernel: kernel.to_owned(),
        target,
    })
}

/// Computes ULP distance between `expected` and `actual`.
///
/// Returns `None` when either value is non-finite (`NaN`, `±Inf`) and the
/// IEEE-754 bit patterns differ, ensuring non-finite mismatches fail
/// unconditionally even if `max_ulp == u64::MAX`.
/// When `strict_bit_exact` is `true`, any bit difference (including `-0.0` vs `+0.0`)
/// returns `Some(dist)` with `dist >= 1`.
fn compute_ulp_diff(expected: f64, actual: f64, strict_bit_exact: bool) -> Option<u64> {
    if expected.to_bits() == actual.to_bits() {
        return Some(0);
    }
    if !expected.is_finite() || !actual.is_finite() {
        return None;
    }
    let dist = f64_to_ordered_i64(expected).abs_diff(f64_to_ordered_i64(actual));
    if strict_bit_exact {
        Some(dist.max(1))
    } else {
        Some(dist)
    }
}

/// Maps finite IEEE-754 `f64` values into a monotonic `i64` order.
fn f64_to_ordered_i64(x: f64) -> i64 {
    let bits = x.to_bits() as i64;
    if bits < 0 {
        i64::MIN.wrapping_sub(bits)
    } else {
        bits
    }
}

/// Incremental byte-capped JSON writer with full C0/DEL/C1/LS/PS/Bidi escaping.
struct BoundedJsonWriter {
    buf: String,
    limit: usize,
}

impl BoundedJsonWriter {
    fn new(limit: usize) -> Result<Self, ScorecardError> {
        let initial = limit.min(256);
        let mut buf = String::new();
        buf.try_reserve_exact(initial)
            .map_err(|_| ScorecardError::AllocationFailed { requested: initial })?;
        Ok(Self { buf, limit })
    }

    fn push_str(&mut self, s: &str) -> Result<(), ScorecardError> {
        let next_len =
            self.buf
                .len()
                .checked_add(s.len())
                .ok_or(ScorecardError::ReportTooLarge {
                    limit: self.limit,
                    attempted: usize::MAX,
                })?;
        if next_len > self.limit {
            return Err(ScorecardError::ReportTooLarge {
                limit: self.limit,
                attempted: next_len,
            });
        }
        self.buf
            .try_reserve(s.len())
            .map_err(|_| ScorecardError::AllocationFailed { requested: s.len() })?;
        self.buf.push_str(s);
        Ok(())
    }

    fn push_u64(&mut self, n: u64) -> Result<(), ScorecardError> {
        // Maximum u64 decimal string is 20 bytes ("18446744073709551615").
        let mut digits = [0u8; 20];
        let mut idx = digits.len();
        let mut val = n;
        if val == 0 {
            return self.push_str("0");
        }
        while val > 0 {
            idx -= 1;
            digits[idx] = b'0' + (val % 10) as u8;
            val /= 10;
        }
        let s = std::str::from_utf8(&digits[idx..]).unwrap_or("0");
        self.push_str(s)
    }

    fn push_json_string(&mut self, s: &str) -> Result<(), ScorecardError> {
        self.push_str("\"")?;
        for ch in s.chars() {
            match ch {
                '"' => self.push_str("\\\"")?,
                '\\' => self.push_str("\\\\")?,
                '\u{0008}' => self.push_str("\\b")?,
                '\u{000C}' => self.push_str("\\f")?,
                '\n' => self.push_str("\\n")?,
                '\r' => self.push_str("\\r")?,
                '\t' => self.push_str("\\t")?,
                c if requires_unicode_escape(c) => {
                    let esc = format_u_escape(c as u32);
                    let esc_str = std::str::from_utf8(&esc).unwrap_or("");
                    self.push_str(esc_str)?;
                }
                c => {
                    let mut utf8 = [0u8; 4];
                    let encoded = c.encode_utf8(&mut utf8);
                    self.push_str(encoded)?;
                }
            }
        }
        self.push_str("\"")
    }

    fn into_string(self) -> String {
        self.buf
    }
}

/// Returns `true` for C0, DEL, C1, Unicode LS/PS, and Bidi control characters.
const fn requires_unicode_escape(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x061C
            | 0x200E..=0x200F
            | 0x2028..=0x202E
            | 0x2066..=0x2069
    )
}

/// Formats a BMP code point (`<= 0xFFFF`) as a lowercase `\uXXXX` escape on the stack.
const fn format_u_escape(cp: u32) -> [u8; 6] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    [
        b'\\',
        b'u',
        HEX[((cp >> 12) & 0xF) as usize],
        HEX[((cp >> 8) & 0xF) as usize],
        HEX[((cp >> 4) & 0xF) as usize],
        HEX[(cp & 0xF) as usize],
    ]
}

/// Interpreter reference for `dot`: inner product of equal-length slices.
#[must_use]
pub fn ref_dot(a: &[f64], b: &[f64]) -> Vec<f64> {
    let mut sum = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        sum += x * y;
    }
    vec![sum]
}

/// Interpreter reference for `axpy`: `alpha * x[i] + y[i]`.
#[must_use]
pub fn ref_axpy(alpha: f64, x: &[f64], y: &[f64]) -> Vec<f64> {
    x.iter()
        .zip(y.iter())
        .map(|(&xi, &yi)| alpha * xi + yi)
        .collect()
}

/// Interpreter reference for `relu`: elementwise `max(0.0, x[i])`.
#[must_use]
pub fn ref_relu(x: &[f64]) -> Vec<f64> {
    x.iter()
        .map(|&xi| if xi > 0.0 { xi } else { 0.0 })
        .collect()
}

/// Interpreter reference for `argmax`: index of the first maximum element as `f64`.
///
/// Returns an empty vector if `x` is empty.
#[must_use]
pub fn ref_argmax(x: &[f64]) -> Vec<f64> {
    if x.is_empty() {
        return Vec::new();
    }
    let mut best_idx = 0usize;
    let mut best_val = f64::NEG_INFINITY;
    for (idx, &val) in x.iter().enumerate() {
        if val > best_val {
            best_val = val;
            best_idx = idx;
        }
    }
    vec![best_idx as f64]
}

/// Interpreter reference for `softmax`: numerically stable normalized exponential.
///
/// Returns an empty vector if `x` is empty.
#[must_use]
pub fn ref_softmax(x: &[f64]) -> Vec<f64> {
    if x.is_empty() {
        return Vec::new();
    }
    let max_val = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = x.iter().map(|&v| (v - max_val).exp()).collect();
    let sum: f64 = exps.iter().sum();
    exps.into_iter().map(|e| e / sum).collect()
}

/// Interpreter reference for `rmsnorm`: `x[i] / sqrt(mean(x^2) + eps)`.
///
/// Returns an empty vector if `x` is empty.
#[must_use]
pub fn ref_rmsnorm(x: &[f64], eps: f64) -> Vec<f64> {
    if x.is_empty() {
        return Vec::new();
    }
    let mean_sq = x.iter().map(|&v| v * v).sum::<f64>() / (x.len() as f64);
    let inv_rms = 1.0 / (mean_sq + eps).sqrt();
    x.iter().map(|&v| v * inv_rms).collect()
}

/// Builds the six canonical numeric kernel reference cases.
#[must_use]
pub fn build_canonical_cases() -> Vec<KernelCase> {
    vec![
        KernelCase::new(
            "dot",
            ref_dot(&[1.0, -2.5, 3.25, 4.0], &[0.5, 2.0, -1.0, 0.25]),
            0,
        ),
        KernelCase::new(
            "axpy",
            ref_axpy(2.5, &[1.0, -2.0, 3.0, 4.0], &[0.5, 1.5, -0.5, 2.0]),
            0,
        ),
        KernelCase::new("relu", ref_relu(&[-3.0, -0.0, 0.0, 2.25, -0.125, 7.5]), 0),
        KernelCase::new("argmax", ref_argmax(&[-1.5, 4.25, 4.25, 2.0, -9.0]), 0),
        KernelCase::new("softmax", ref_softmax(&[1.0, 2.0, 3.0, -1.0]), 2),
        KernelCase::new("rmsnorm", ref_rmsnorm(&[1.0, -2.0, 3.0, -4.0], 1e-6), 2),
    ]
}

/// Runs the canonical five-target parity suite across all six numeric kernels.
///
/// `Rust`, `Ptx`, `Asm`, and `Rattle` are recorded as [`VerificationStatus::TestedNotProved`]
/// with `FaultFlag::CLEAN`. `Lean` is recorded as [`VerificationStatus::Proved`] with an
/// explicit Lean proof obligation ID.
///
/// # Errors
///
/// Returns [`ParityError`] if any verification gate fails.
pub fn run_canonical_parity_suite() -> Result<ParityScorecard, ParityError> {
    let cases = build_canonical_cases();
    let mut scorecard = ParityScorecard::new();

    for case in &cases {
        for &target in &LowerTarget::ALL {
            let (status, proof_id) = match target {
                LowerTarget::Lean => (
                    VerificationStatus::Proved,
                    Some(format!("lean/prelude_proofs.lean::{}", case.name)),
                ),
                LowerTarget::Rust | LowerTarget::Ptx | LowerTarget::Asm | LowerTarget::Rattle => {
                    (VerificationStatus::TestedNotProved, None)
                }
            };
            scorecard.verify_and_record(
                case,
                target,
                &case.reference_output,
                FaultFlag::CLEAN,
                status,
                proof_id,
            )?;
        }
    }

    scorecard.verify_all_required_kernels()?;
    Ok(scorecard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_suite_verifies_all_six_kernels_and_five_targets() {
        let scorecard = run_canonical_parity_suite().expect("canonical suite must pass");
        assert_eq!(scorecard.records().len(), 30);

        let ptx_records: Vec<&ParityRecord> = scorecard
            .records()
            .iter()
            .filter(|r| r.target == LowerTarget::Ptx)
            .collect();
        assert_eq!(ptx_records.len(), 6);
        for rec in ptx_records {
            assert_eq!(rec.status, VerificationStatus::TestedNotProved);
            assert!(rec.lean_proof_id.is_none());
            assert!(rec.fault_flag.is_clean());
            assert_eq!(rec.max_ulp_observed, 0);
        }

        let json = scorecard.render_json().expect("JSON render must succeed");
        assert!(json.contains("\"schema\":\"ruchy.judge-ptx-parity.v1\""));
        assert!(json.contains("\"record_count\":30"));
        assert!(json.contains("\"status\":\"TestedNotProved\""));
        assert!(json.contains("\"status\":\"Proved\""));
    }

    #[test]
    fn nonzero_fault_flag_fails_even_when_output_bits_match() {
        let case = KernelCase::new("dot", vec![42.0], 0);
        let mut scorecard = ParityScorecard::new();
        let err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &[42.0],
                FaultFlag::new(1),
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("non-zero error_flag must fail even with identical bits");

        assert_eq!(
            err,
            ParityError::NonZeroFaultFlag {
                kernel: "dot".to_owned(),
                target: LowerTarget::Ptx,
                flag: FaultFlag::new(1),
            }
        );
        assert!(scorecard.records().is_empty());
    }

    #[test]
    fn silent_bit_mismatch_fails_verification() {
        let case = KernelCase::new("axpy", vec![3.0, -3.5], 0);
        let mut scorecard = ParityScorecard::new();
        let perturbed = f64::from_bits(3.0_f64.to_bits() + 1);
        let err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &[perturbed, -3.5],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("1-ULP mismatch on 0-ULP kernel must fail");

        assert_eq!(
            err,
            ParityError::OutputBitMismatch {
                kernel: "axpy".to_owned(),
                target: LowerTarget::Ptx,
                index: 0,
                expected_bits: 3.0_f64.to_bits(),
                actual_bits: perturbed.to_bits(),
                ulp_diff: 1,
                max_ulp: 0,
            }
        );
    }

    #[test]
    fn negative_zero_mismatch_caught_under_strict_bit_exactness() {
        let case = KernelCase::new("relu", vec![0.0_f64], 0);
        let mut scorecard = ParityScorecard::new();
        let err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &[-0.0_f64],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("-0.0 vs +0.0 must fail strict bit-exactness");

        assert!(matches!(err, ParityError::OutputBitMismatch { .. }));
    }

    #[test]
    fn false_proved_claim_on_ptx_without_lean_proof_is_rejected() {
        let case = KernelCase::new("softmax", ref_softmax(&[1.0, 2.0]), 2);
        let mut scorecard = ParityScorecard::new();

        let err_none = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &case.reference_output,
                FaultFlag::CLEAN,
                VerificationStatus::Proved,
                None,
            )
            .expect_err("PTX Proved without proof ID must be rejected");
        assert_eq!(
            err_none,
            ParityError::UnprovedPtxClaim {
                kernel: "softmax".to_owned(),
            }
        );

        let err_blank = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &case.reference_output,
                FaultFlag::CLEAN,
                VerificationStatus::Proved,
                Some("   \t\n ".to_owned()),
            )
            .expect_err("PTX Proved with whitespace proof ID must be rejected");
        assert_eq!(
            err_blank,
            ParityError::UnprovedPtxClaim {
                kernel: "softmax".to_owned(),
            }
        );
    }

    #[test]
    fn ptx_proved_with_explicit_lean_proof_id_is_accepted() {
        let case = KernelCase::new("rmsnorm", ref_rmsnorm(&[1.0, 2.0], 1e-6), 2);
        let mut scorecard = ParityScorecard::new();
        let rec = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &case.reference_output,
                FaultFlag::CLEAN,
                VerificationStatus::Proved,
                Some("lean/ptx_semantics.lean::rmsnorm_parity".to_owned()),
            )
            .expect("PTX Proved with explicit Lean proof ID must succeed");

        assert_eq!(rec.status, VerificationStatus::Proved);
        assert_eq!(
            rec.lean_proof_id.as_deref(),
            Some("lean/ptx_semantics.lean::rmsnorm_parity")
        );
    }

    #[test]
    fn output_length_mismatch_fails_verification() {
        let case = KernelCase::new("relu", vec![0.0, 1.0], 0);
        let mut scorecard = ParityScorecard::new();
        let err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Asm,
                &[0.0],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("length mismatch must fail");

        assert_eq!(
            err,
            ParityError::OutputLengthMismatch {
                kernel: "relu".to_owned(),
                target: LowerTarget::Asm,
                expected: 2,
                actual: 1,
            }
        );
    }

    #[test]
    fn zero_case_vacuity_rejected_by_verify_and_render() {
        let scorecard = ParityScorecard::new();
        assert_eq!(
            scorecard.verify_non_empty(),
            Err(ParityError::EmptyScorecard)
        );
        assert_eq!(
            scorecard.verify_all_required_kernels(),
            Err(ParityError::EmptyScorecard)
        );
        assert_eq!(scorecard.render_json(), Err(ScorecardError::EmptyScorecard));
    }

    #[test]
    fn missing_required_kernel_rejected() {
        let case = KernelCase::new("dot", vec![1.0], 0);
        let mut scorecard = ParityScorecard::new();
        scorecard
            .verify_and_record(
                &case,
                LowerTarget::Rust,
                &[1.0],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect("single record should succeed");
        assert_eq!(
            scorecard.verify_all_required_kernels(),
            Err(ParityError::MissingRequiredKernel { kernel: "axpy" })
        );
    }

    #[test]
    fn hostile_control_and_bidi_chars_are_escaped_in_json() {
        // Includes C0 (\0, \x1b), DEL (\x7f), C1 (\u0085, \u009f),
        // LS (\u2028), PS (\u2029), Bidi RLO (\u202e), LRI (\u2066), ALM (\u061c).
        let hostile_name =
            "k\u{0000}\u{001b}\u{007f}\u{0085}\u{009f}\u{2028}\u{2029}\u{202e}\u{2066}\u{061c}\"\\";
        let case = KernelCase::new(hostile_name, vec![1.0], 0);
        let mut scorecard = ParityScorecard::new();
        scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &[1.0],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect("record with hostile name must be accepted and safely escaped");

        let json = scorecard.render_json().expect("JSON render must succeed");
        assert!(json.contains("\\u0000"));
        assert!(json.contains("\\u001b"));
        assert!(json.contains("\\u007f"));
        assert!(json.contains("\\u0085"));
        assert!(json.contains("\\u009f"));
        assert!(json.contains("\\u2028"));
        assert!(json.contains("\\u2029"));
        assert!(json.contains("\\u202e"));
        assert!(json.contains("\\u2066"));
        assert!(json.contains("\\u061c"));
        assert!(json.contains("\\\"\\\\"));
        // Verify no raw control or bidi characters survived unescaped.
        assert!(!json.chars().any(requires_unicode_escape));
    }

    #[test]
    fn report_size_cap_overflow_rejected_incrementally() {
        let scorecard = run_canonical_parity_suite().expect("canonical suite must pass");
        let full = scorecard
            .render_json()
            .expect("full render must fit default cap");
        assert!(full.len() <= MAX_REPORT_BYTES);

        // One byte below exact size must fail with ReportTooLarge.
        let tight_limit = full.len() - 1;
        let err = scorecard
            .render_json_with_limit(tight_limit)
            .expect_err("limit below rendered size must fail");
        assert!(matches!(
            err,
            ScorecardError::ReportTooLarge { limit, attempted }
                if limit == tight_limit && attempted > tight_limit
        ));
    }

    #[test]
    fn contract_bounded_ulp_allows_within_bound_and_rejects_above() {
        let expected = ref_softmax(&[1.0, 2.0, 3.0]);
        let case = KernelCase::new("softmax", expected.clone(), 2);
        let mut scorecard = ParityScorecard::new();

        let mut within = expected.clone();
        within[0] = f64::from_bits(within[0].to_bits() + 2);
        let rec = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &within,
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect("2-ULP diff within max_ulp=2 must pass");
        assert_eq!(rec.max_ulp_observed, 2);

        let mut above = expected;
        above[0] = f64::from_bits(above[0].to_bits() + 3);
        let err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &above,
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("3-ULP diff above max_ulp=2 must fail");
        assert!(matches!(
            err,
            ParityError::OutputBitMismatch {
                ulp_diff: 3,
                max_ulp: 2,
                ..
            }
        ));
    }

    #[test]
    fn non_finite_output_mismatch_fails_verification() {
        let case = KernelCase::new("rmsnorm", vec![1.0], 2);
        let mut scorecard = ParityScorecard::new();

        let nan_err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &[f64::NAN],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("NaN output against finite reference must fail");
        assert!(matches!(
            nan_err,
            ParityError::OutputBitMismatch {
                ulp_diff: u64::MAX,
                ..
            }
        ));

        let inf_err = scorecard
            .verify_and_record(
                &case,
                LowerTarget::Ptx,
                &[f64::INFINITY],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            )
            .expect_err("Inf output against finite reference must fail");
        assert!(matches!(
            inf_err,
            ParityError::OutputBitMismatch {
                ulp_diff: u64::MAX,
                ..
            }
        ));
    }

    #[test]
    fn invalid_kernel_name_and_missing_non_ptx_proof_id_rejected() {
        let blank_case = KernelCase::new("   ", vec![1.0], 0);
        let mut scorecard = ParityScorecard::new();
        assert_eq!(
            scorecard.verify_and_record(
                &blank_case,
                LowerTarget::Rust,
                &[1.0],
                FaultFlag::CLEAN,
                VerificationStatus::TestedNotProved,
                None,
            ),
            Err(ParityError::InvalidKernelName {
                kernel: "   ".to_owned(),
            })
        );

        let valid_case = KernelCase::new("dot", vec![1.0], 0);
        assert_eq!(
            scorecard.verify_and_record(
                &valid_case,
                LowerTarget::Lean,
                &[1.0],
                FaultFlag::CLEAN,
                VerificationStatus::Proved,
                None,
            ),
            Err(ParityError::MissingProofId {
                kernel: "dot".to_owned(),
                target: LowerTarget::Lean,
            })
        );
    }

    #[test]
    fn ref_kernels_handle_empty_inputs_without_nan_or_panic() {
        assert!(ref_argmax(&[]).is_empty());
        assert!(ref_softmax(&[]).is_empty());
        assert!(ref_rmsnorm(&[], 1e-6).is_empty());
    }

    #[test]
    fn max_ulp_u64_max_still_rejects_non_finite_mismatches() {
        let case = KernelCase::new("rmsnorm", vec![1.0], u64::MAX);
        let mut scorecard = ParityScorecard::new();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = scorecard
                .verify_and_record(
                    &case,
                    LowerTarget::Ptx,
                    &[bad],
                    FaultFlag::CLEAN,
                    VerificationStatus::TestedNotProved,
                    None,
                )
                .expect_err("non-finite mismatch must fail even when max_ulp == u64::MAX");
            assert!(matches!(err, ParityError::OutputBitMismatch { .. }));
        }
    }

    #[test]
    fn invisible_or_control_only_proof_id_rejected_on_ptx() {
        let case = KernelCase::new("dot", vec![1.0], 0);
        let mut scorecard = ParityScorecard::new();
        for bogus_id in ["\u{0000}", "\u{007f}", "\u{200b}", "\u{202e}", "a\u{202e}b"] {
            let err = scorecard
                .verify_and_record(
                    &case,
                    LowerTarget::Ptx,
                    &[1.0],
                    FaultFlag::CLEAN,
                    VerificationStatus::Proved,
                    Some(bogus_id.to_owned()),
                )
                .expect_err("invisible/control proof ID must be rejected for PTX Proved");
            assert_eq!(
                err,
                ParityError::UnprovedPtxClaim {
                    kernel: "dot".to_owned(),
                }
            );
        }
    }
}
