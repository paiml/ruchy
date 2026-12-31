//! Deterministic R1-R13 diet-specification compliance ledger for Ruchy 5.0.
//!
//! This crate evaluates release compliance against requirements `R1` through `R13`
//! of `docs/specifications/ruchy-5.0-diet.md` using exact checked-integer and
//! basis-point (`bps`) arithmetic, fail-closed single-release waiver validation,
//! bounded canonical RFC 8259 JSON receipt rendering, and pure-Rust FIPS 180-4
//! SHA-256 digesting.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeMap;
use std::fmt;

/// Basis-point denominator representing 1.0000x (100.00%).
pub const BPS_SCALE: u128 = 10_000;

/// Maximum serialized canonical JSON receipt size in bytes (64 KiB).
pub const MAX_RECEIPT_BYTES: usize = 65_536;

/// Maximum UTF-8 byte length of any single validated string field.
pub const MAX_STRING_BYTES: usize = 1_024;

/// Maximum number of metric checks allowed per requirement entry.
pub const MAX_METRICS_PER_REQUIREMENT: usize = 16;

/// Total number of specification requirements governed by this ledger (`R1`..`R13`).
pub const REQUIREMENT_COUNT: usize = 13;

/// Domain separation prefix hashed immediately before the canonical JSON receipt.
pub const RECEIPT_DOMAIN_PREFIX: &str = "ruchy-diet-spec-ledger/v1\n";

/// Specification requirement identifier (`R1` through `R13`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequirementId {
    /// R1: No third-party crates in the default build.
    R1 = 1,
    /// R2: aprender primitives built in and callable with no import.
    R2 = 2,
    /// R3: Edit-to-result beats incremental Rust build and run.
    R3 = 3,
    /// R4: Emitted Rust beats hand-written safe Rust across both tracks.
    R4 = 4,
    /// R5: Fast one-pass JIT meeting codegen, startup, and steady-state targets.
    R5 = 5,
    /// R6: Terse grammar (production count cap and lexical token reduction).
    R6 = 6,
    /// R7: WASM is first class with matching pure-program outputs.
    R7 = 7,
    /// R8: MCP is first class over std-only stdio and loopback/TLS HTTP.
    R8 = 8,
    /// R9: Provable transpiled output (Rust, pv contract, Lean 4 obligations).
    R9 = 9,
    /// R10: No panics, termination for total functions, contracts hold.
    R10 = 10,
    /// R11: No data races and no secret leaks.
    R11 = 11,
    /// R12: Three skins (terse, YAML, English/voice) lower to byte-identical IR.
    R12 = 12,
    /// R13: Clean release build is 10x cheaper in wall time and peak memory.
    R13 = 13,
}

impl RequirementId {
    /// All 13 specification requirements in canonical ascending order.
    pub const ALL: [RequirementId; REQUIREMENT_COUNT] = [
        RequirementId::R1,
        RequirementId::R2,
        RequirementId::R3,
        RequirementId::R4,
        RequirementId::R5,
        RequirementId::R6,
        RequirementId::R7,
        RequirementId::R8,
        RequirementId::R9,
        RequirementId::R10,
        RequirementId::R11,
        RequirementId::R12,
        RequirementId::R13,
    ];

    /// Canonical string identifier (`"R1"` through `"R13"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            RequirementId::R1 => "R1",
            RequirementId::R2 => "R2",
            RequirementId::R3 => "R3",
            RequirementId::R4 => "R4",
            RequirementId::R5 => "R5",
            RequirementId::R6 => "R6",
            RequirementId::R7 => "R7",
            RequirementId::R8 => "R8",
            RequirementId::R9 => "R9",
            RequirementId::R10 => "R10",
            RequirementId::R11 => "R11",
            RequirementId::R12 => "R12",
            RequirementId::R13 => "R13",
        }
    }

    /// Parses an exact canonical requirement identifier (`"R1"`..`"R13"`).
    pub fn parse(input: &str) -> Result<Self, LedgerError> {
        match input {
            "R1" => Ok(RequirementId::R1),
            "R2" => Ok(RequirementId::R2),
            "R3" => Ok(RequirementId::R3),
            "R4" => Ok(RequirementId::R4),
            "R5" => Ok(RequirementId::R5),
            "R6" => Ok(RequirementId::R6),
            "R7" => Ok(RequirementId::R7),
            "R8" => Ok(RequirementId::R8),
            "R9" => Ok(RequirementId::R9),
            "R10" => Ok(RequirementId::R10),
            "R11" => Ok(RequirementId::R11),
            "R12" => Ok(RequirementId::R12),
            "R13" => Ok(RequirementId::R13),
            _ => Err(LedgerError::InvalidRequirementId(input.to_string())),
        }
    }
}

impl fmt::Display for RequirementId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Exact integer comparison operator for a compliance metric check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonOp {
    /// Actual value must be less than or equal to the threshold (`<=`).
    AtMost,
    /// Actual value must be greater than or equal to the threshold (`>=`).
    AtLeast,
    /// Actual value must be strictly greater than the threshold (`>`).
    GreaterThan,
    /// Actual value must equal the threshold (`==`).
    Equal,
}

impl ComparisonOp {
    /// Canonical lowercase JSON token for this operator.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ComparisonOp::AtMost => "at_most",
            ComparisonOp::AtLeast => "at_least",
            ComparisonOp::GreaterThan => "greater_than",
            ComparisonOp::Equal => "equal",
        }
    }

    #[must_use]
    const fn eval_u128(self, lhs: u128, rhs: u128) -> bool {
        match self {
            ComparisonOp::AtMost => lhs <= rhs,
            ComparisonOp::AtLeast => lhs >= rhs,
            ComparisonOp::GreaterThan => lhs > rhs,
            ComparisonOp::Equal => lhs == rhs,
        }
    }
}

/// Exact integer or basis-point metric comparison against a cap or target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetricCheck {
    /// Direct integer comparison (`actual <op> threshold`) in a named unit.
    Absolute {
        /// Human-readable metric identifier.
        name: String,
        /// Unit label (for example `"crates"`, `"us"`, `"productions"`, `"bps"`).
        unit: String,
        /// Comparison operator.
        op: ComparisonOp,
        /// Measured integer value.
        actual: u64,
        /// Specification cap or target.
        threshold: u64,
    },
    /// Exact rational basis-point comparison: `(numerator / denominator) * 10_000 <op> target_bps`.
    ///
    /// Evaluated via checked `u128` cross-multiplication:
    /// `numerator * 10_000 <op> target_bps * denominator`.
    RatioBps {
        /// Human-readable metric identifier.
        name: String,
        /// Measured numerator.
        numerator: u64,
        /// Measured denominator (must be non-zero).
        denominator: u64,
        /// Comparison operator.
        op: ComparisonOp,
        /// Target in basis points (`10_000` = `1.0000x`).
        target_bps: u64,
    },
}

impl MetricCheck {
    /// Constructs an absolute integer metric check.
    #[must_use]
    pub fn absolute(
        name: impl Into<String>,
        unit: impl Into<String>,
        op: ComparisonOp,
        actual: u64,
        threshold: u64,
    ) -> Self {
        Self::Absolute {
            name: name.into(),
            unit: unit.into(),
            op,
            actual,
            threshold,
        }
    }

    /// Constructs a rational basis-point metric check.
    #[must_use]
    pub fn ratio_bps(
        name: impl Into<String>,
        numerator: u64,
        denominator: u64,
        op: ComparisonOp,
        target_bps: u64,
    ) -> Self {
        Self::RatioBps {
            name: name.into(),
            numerator,
            denominator,
            op,
            target_bps,
        }
    }

    /// Returns the metric name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            MetricCheck::Absolute { name, .. } | MetricCheck::RatioBps { name, .. } => name,
        }
    }

    fn evaluate(&self, req_id: RequirementId) -> Result<bool, LedgerError> {
        match self {
            MetricCheck::Absolute {
                name,
                unit,
                op,
                actual,
                threshold,
            } => {
                validate_required_text("metric.name", name)?;
                validate_required_text("metric.unit", unit)?;
                Ok(op.eval_u128(u128::from(*actual), u128::from(*threshold)))
            }
            MetricCheck::RatioBps {
                name,
                numerator,
                denominator,
                op,
                target_bps,
            } => {
                validate_required_text("metric.name", name)?;
                if *denominator == 0 {
                    return Err(LedgerError::ZeroDenominator {
                        requirement: req_id,
                        metric: name.clone(),
                    });
                }
                let lhs = u128::from(*numerator)
                    .checked_mul(BPS_SCALE)
                    .ok_or_else(|| LedgerError::ArithmeticOverflow {
                        requirement: req_id,
                        metric: name.clone(),
                    })?;
                let rhs = u128::from(*target_bps)
                    .checked_mul(u128::from(*denominator))
                    .ok_or_else(|| LedgerError::ArithmeticOverflow {
                        requirement: req_id,
                        metric: name.clone(),
                    })?;
                Ok(op.eval_u128(lhs, rhs))
            }
        }
    }
}

/// Measurement status of a single requirement entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Measurement {
    /// Requirement was measured with one or more exact integer/bps checks.
    Measured(Vec<MetricCheck>),
    /// Requirement was not measured for this release.
    NotMeasured,
}

/// Single-release owner waiver attached to a requirement entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiver {
    /// Exact release tag this waiver authorizes (must match the evaluated release).
    pub release_tag: String,
    /// Written rationale explaining why this requirement is waived for this release.
    pub rationale: String,
    /// Must be `true`; multi-release or standing waivers are rejected fail-closed.
    pub single_release_only: bool,
}

impl Waiver {
    /// Constructs a waiver record.
    #[must_use]
    pub fn new(
        release_tag: impl Into<String>,
        rationale: impl Into<String>,
        single_release_only: bool,
    ) -> Self {
        Self {
            release_tag: release_tag.into(),
            rationale: rationale.into(),
            single_release_only,
        }
    }
}

/// Input entry for a single requirement (`R1`..`R13`) in a release ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementEntry {
    /// Specification requirement identifier.
    pub id: RequirementId,
    /// Measurement data or `NotMeasured`.
    pub measurement: Measurement,
    /// Optional single-release waiver.
    pub waiver: Option<Waiver>,
}

impl RequirementEntry {
    /// Creates a measured requirement entry with no waiver.
    #[must_use]
    pub fn measured(id: RequirementId, metrics: Vec<MetricCheck>) -> Self {
        Self {
            id,
            measurement: Measurement::Measured(metrics),
            waiver: None,
        }
    }

    /// Creates an unmeasured requirement entry with no waiver.
    #[must_use]
    pub fn not_measured(id: RequirementId) -> Self {
        Self {
            id,
            measurement: Measurement::NotMeasured,
            waiver: None,
        }
    }

    /// Attaches a waiver to this requirement entry.
    #[must_use]
    pub fn with_waiver(mut self, waiver: Waiver) -> Self {
        self.waiver = Some(waiver);
        self
    }
}

/// Input ledger describing a candidate release across `R1`..`R13`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerInput {
    /// Release version being evaluated (for example `"v5.22.0"`).
    pub release_version: String,
    /// Requirement entries; must cover all 13 requirements with no duplicates.
    pub entries: Vec<RequirementEntry>,
}

/// Per-requirement verdict in the four-state compliance lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequirementVerdict {
    /// All measured metrics satisfied their caps/targets.
    Pass,
    /// Requirement did not pass on its own, but carries a valid single-release waiver.
    Waived,
    /// Requirement failed a metric check or carried an invalid/expired/unjustified waiver.
    Fail,
    /// Requirement was not measured and has no valid waiver.
    NotMeasured,
}

impl RequirementVerdict {
    /// Canonical JSON token for this requirement verdict.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            RequirementVerdict::Pass => "Pass",
            RequirementVerdict::Waived => "Waived",
            RequirementVerdict::Fail => "Fail",
            RequirementVerdict::NotMeasured => "NotMeasured",
        }
    }
}

impl fmt::Display for RequirementVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Overall release compliance verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseVerdict {
    /// All 13 requirements passed with 0 `Fail`, 0 `NotMeasured`, and 0 `Waived`.
    Approved,
    /// All 13 requirements accounted for with 0 `Fail`, 0 `NotMeasured`, and >= 1 valid `Waived`.
    ApprovedWithWaiver,
    /// One or more requirements are `Fail` or `NotMeasured`.
    Rejected,
}

impl ReleaseVerdict {
    /// Canonical JSON token for this release verdict.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            ReleaseVerdict::Approved => "Approved",
            ReleaseVerdict::ApprovedWithWaiver => "ApprovedWithWaiver",
            ReleaseVerdict::Rejected => "Rejected",
        }
    }
}

impl fmt::Display for ReleaseVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Reason a waiver was rejected fail-closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaiverRejection {
    /// `single_release_only` was `false`.
    NotSingleReleaseOnly,
    /// `release_tag` was empty or whitespace-only.
    EmptyReleaseTag,
    /// `release_tag` did not match the evaluated `release_version`.
    CrossReleaseOrExpired,
    /// `rationale` was empty or whitespace-only.
    EmptyRationale,
}

impl WaiverRejection {
    /// Canonical JSON token for this waiver rejection reason.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            WaiverRejection::NotSingleReleaseOnly => "not_single_release_only",
            WaiverRejection::EmptyReleaseTag => "empty_release_tag",
            WaiverRejection::CrossReleaseOrExpired => "cross_release_or_expired",
            WaiverRejection::EmptyRationale => "empty_rationale",
        }
    }
}

/// Evaluated result for a single metric check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedMetric {
    /// Original metric check definition.
    pub check: MetricCheck,
    /// Whether the metric satisfied its cap/target.
    pub passed: bool,
}

/// Evaluated result for a single requirement (`R1`..`R13`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedRequirement {
    /// Specification requirement identifier.
    pub id: RequirementId,
    /// Evaluated verdict in the four-state lattice.
    pub verdict: RequirementVerdict,
    /// Evaluated metrics (empty iff the requirement was `NotMeasured`).
    pub metrics: Vec<EvaluatedMetric>,
    /// Original waiver, if one was supplied.
    pub waiver: Option<Waiver>,
    /// Present when a supplied waiver was rejected fail-closed.
    pub waiver_rejection: Option<WaiverRejection>,
}

/// Summary counts across the 13 requirements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerdictCounts {
    /// Number of `Pass` requirements.
    pub pass: usize,
    /// Number of `Waived` requirements.
    pub waived: usize,
    /// Number of `Fail` requirements.
    pub fail: usize,
    /// Number of `NotMeasured` requirements.
    pub not_measured: usize,
}

/// Evaluated compliance ledger with canonical RFC 8259 JSON receipt and SHA-256 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedLedger {
    release_version: String,
    release_verdict: ReleaseVerdict,
    counts: VerdictCounts,
    requirements: Vec<EvaluatedRequirement>,
    canonical_json: String,
    receipt_sha256: String,
}

impl EvaluatedLedger {
    /// Release version evaluated by this ledger.
    #[must_use]
    pub fn release_version(&self) -> &str {
        &self.release_version
    }

    /// Overall release verdict (`Approved`, `ApprovedWithWaiver`, or `Rejected`).
    #[must_use]
    pub const fn release_verdict(&self) -> ReleaseVerdict {
        self.release_verdict
    }

    /// Per-state counts across `R1`..`R13`.
    #[must_use]
    pub const fn counts(&self) -> VerdictCounts {
        self.counts
    }

    /// Evaluated requirement entries in canonical `R1`..`R13` order.
    #[must_use]
    pub fn requirements(&self) -> &[EvaluatedRequirement] {
        &self.requirements
    }

    /// Canonical RFC 8259 JSON receipt (bounded by `MAX_RECEIPT_BYTES`).
    #[must_use]
    pub fn canonical_json(&self) -> &str {
        &self.canonical_json
    }

    /// Lowercase 64-hex-character FIPS 180-4 SHA-256 digest of the domain-separated receipt.
    #[must_use]
    pub fn receipt_sha256(&self) -> &str {
        &self.receipt_sha256
    }
}

/// Errors returned when validating or evaluating a diet-specification ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    /// Unrecognized requirement identifier string.
    InvalidRequirementId(String),
    /// Duplicate requirement entry in input.
    DuplicateRequirement(RequirementId),
    /// One or more of `R1`..`R13` were omitted from the input.
    MissingRequirements(Vec<RequirementId>),
    /// A `Measured` requirement contained zero metric checks.
    EmptyMetrics(RequirementId),
    /// A requirement exceeded `MAX_METRICS_PER_REQUIREMENT`.
    TooManyMetrics {
        /// Requirement identifier.
        requirement: RequirementId,
        /// Metric count supplied.
        count: usize,
        /// Maximum allowed metric count.
        limit: usize,
    },
    /// A `RatioBps` metric had a zero denominator.
    ZeroDenominator {
        /// Requirement identifier.
        requirement: RequirementId,
        /// Metric name.
        metric: String,
    },
    /// Checked `u128` arithmetic overflowed while evaluating a metric.
    ArithmeticOverflow {
        /// Requirement identifier.
        requirement: RequirementId,
        /// Metric name.
        metric: String,
    },
    /// A required text field was empty or whitespace-only.
    EmptyField(&'static str),
    /// A text field exceeded `MAX_STRING_BYTES`.
    FieldTooLong {
        /// Field name.
        field: &'static str,
        /// Observed byte length.
        len: usize,
        /// Maximum allowed byte length.
        limit: usize,
    },
    /// A text field contained a forbidden control, separator, or Bidi code point.
    ForbiddenCharacter {
        /// Field name.
        field: &'static str,
        /// Forbidden Unicode scalar value.
        code_point: u32,
    },
    /// Serialized receipt would exceed `MAX_RECEIPT_BYTES`.
    ReceiptTooLarge {
        /// Configured byte limit.
        limit: usize,
    },
    /// A frozen golden scenario did not match its expected verdict, counts, or digest.
    GoldenMismatch {
        /// Scenario name.
        scenario: &'static str,
        /// Human-readable mismatch detail.
        detail: String,
    },
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::InvalidRequirementId(id) => {
                write!(f, "invalid requirement id: {id:?} (expected R1..R13)")
            }
            LedgerError::DuplicateRequirement(id) => {
                write!(f, "duplicate requirement entry: {id}")
            }
            LedgerError::MissingRequirements(ids) => {
                write!(f, "missing required specification entries:")?;
                for id in ids {
                    write!(f, " {id}")?;
                }
                Ok(())
            }
            LedgerError::EmptyMetrics(id) => {
                write!(
                    f,
                    "measured requirement {id} must include at least one metric"
                )
            }
            LedgerError::TooManyMetrics {
                requirement,
                count,
                limit,
            } => write!(
                f,
                "requirement {requirement} has {count} metrics (limit {limit})"
            ),
            LedgerError::ZeroDenominator {
                requirement,
                metric,
            } => write!(
                f,
                "zero denominator in ratio metric {metric:?} for {requirement}"
            ),
            LedgerError::ArithmeticOverflow {
                requirement,
                metric,
            } => write!(
                f,
                "checked integer overflow in metric {metric:?} for {requirement}"
            ),
            LedgerError::EmptyField(field) => {
                write!(f, "required field {field} must not be empty or whitespace")
            }
            LedgerError::FieldTooLong { field, len, limit } => {
                write!(f, "field {field} length {len} exceeds limit {limit} bytes")
            }
            LedgerError::ForbiddenCharacter { field, code_point } => write!(
                f,
                "field {field} contains forbidden Unicode code point U+{code_point:04X}"
            ),
            LedgerError::ReceiptTooLarge { limit } => {
                write!(f, "canonical JSON receipt exceeds limit of {limit} bytes")
            }
            LedgerError::GoldenMismatch { scenario, detail } => {
                write!(f, "golden scenario {scenario:?} mismatch: {detail}")
            }
        }
    }
}

impl std::error::Error for LedgerError {}

/// Returns `true` if `ch` is a forbidden C0, DEL, C1, LS, PS, or Bidi control character.
#[must_use]
pub const fn is_forbidden_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x061C
            | 0x200E
            | 0x200F
            | 0x2028
            | 0x2029
            | 0x202A..=0x202E
            | 0x2066..=0x2069
    )
}

/// Validates a text field for length and forbidden control/separator/Bidi characters.
fn validate_text_chars(field: &'static str, value: &str) -> Result<(), LedgerError> {
    if value.len() > MAX_STRING_BYTES {
        return Err(LedgerError::FieldTooLong {
            field,
            len: value.len(),
            limit: MAX_STRING_BYTES,
        });
    }
    for ch in value.chars() {
        if is_forbidden_char(ch) {
            return Err(LedgerError::ForbiddenCharacter {
                field,
                code_point: ch as u32,
            });
        }
    }
    Ok(())
}

/// Validates a non-empty text field for length, non-whitespace content, and forbidden characters.
fn validate_required_text(field: &'static str, value: &str) -> Result<(), LedgerError> {
    validate_text_chars(field, value)?;
    if value.trim().is_empty() {
        return Err(LedgerError::EmptyField(field));
    }
    Ok(())
}

/// Validates a waiver fail-closed against the evaluated release version.
///
/// Control characters and length limits are always enforced as hard input errors;
/// semantic waiver defects (not single-release, empty tag, cross-release tag,
/// empty rationale) are returned as `Err(WaiverRejection)` so the requirement
/// evaluates to `RequirementVerdict::Fail`.
fn validate_waiver(
    waiver: &Waiver,
    evaluated_release: &str,
) -> Result<Result<(), WaiverRejection>, LedgerError> {
    validate_text_chars("waiver.release_tag", &waiver.release_tag)?;
    validate_text_chars("waiver.rationale", &waiver.rationale)?;

    if !waiver.single_release_only {
        return Ok(Err(WaiverRejection::NotSingleReleaseOnly));
    }
    if waiver.release_tag.trim().is_empty() {
        return Ok(Err(WaiverRejection::EmptyReleaseTag));
    }
    if waiver.release_tag != evaluated_release {
        return Ok(Err(WaiverRejection::CrossReleaseOrExpired));
    }
    if waiver.rationale.trim().is_empty() {
        return Ok(Err(WaiverRejection::EmptyRationale));
    }
    Ok(Ok(()))
}

/// Evaluates a candidate release ledger against `R1`..`R13` using `MAX_RECEIPT_BYTES`.
pub fn evaluate_ledger(input: &LedgerInput) -> Result<EvaluatedLedger, LedgerError> {
    evaluate_ledger_with_limit(input, MAX_RECEIPT_BYTES)
}

fn index_entries(
    entries: &[RequirementEntry],
) -> Result<BTreeMap<RequirementId, &RequirementEntry>, LedgerError> {
    let mut by_id: BTreeMap<RequirementId, &RequirementEntry> = BTreeMap::new();
    for entry in entries {
        if by_id.insert(entry.id, entry).is_some() {
            return Err(LedgerError::DuplicateRequirement(entry.id));
        }
    }
    let missing: Vec<RequirementId> = RequirementId::ALL
        .iter()
        .copied()
        .filter(|id| !by_id.contains_key(id))
        .collect();
    if !missing.is_empty() {
        return Err(LedgerError::MissingRequirements(missing));
    }
    Ok(by_id)
}

fn evaluate_metrics(
    id: RequirementId,
    checks: &[MetricCheck],
) -> Result<(Vec<EvaluatedMetric>, bool), LedgerError> {
    if checks.is_empty() {
        return Err(LedgerError::EmptyMetrics(id));
    }
    if checks.len() > MAX_METRICS_PER_REQUIREMENT {
        return Err(LedgerError::TooManyMetrics {
            requirement: id,
            count: checks.len(),
            limit: MAX_METRICS_PER_REQUIREMENT,
        });
    }
    let mut eval_metrics = Vec::with_capacity(checks.len());
    let mut all_passed = true;
    for check in checks {
        let passed = check.evaluate(id)?;
        if !passed {
            all_passed = false;
        }
        eval_metrics.push(EvaluatedMetric {
            check: check.clone(),
            passed,
        });
    }
    Ok((eval_metrics, all_passed))
}

fn evaluate_requirement(
    id: RequirementId,
    entry: &RequirementEntry,
    release_version: &str,
) -> Result<EvaluatedRequirement, LedgerError> {
    let waiver_status = match &entry.waiver {
        Some(w) => Some(validate_waiver(w, release_version)?),
        None => None,
    };

    let (metrics, verdict, waiver_rejection) = match &entry.measurement {
        Measurement::Measured(checks) => {
            let (eval_metrics, all_passed) = evaluate_metrics(id, checks)?;
            match (all_passed, waiver_status) {
                (_, Some(Err(rej))) => (eval_metrics, RequirementVerdict::Fail, Some(rej)),
                (true, _) => (eval_metrics, RequirementVerdict::Pass, None),
                (false, Some(Ok(()))) => (eval_metrics, RequirementVerdict::Waived, None),
                (false, None) => (eval_metrics, RequirementVerdict::Fail, None),
            }
        }
        Measurement::NotMeasured => match waiver_status {
            Some(Ok(())) => (Vec::new(), RequirementVerdict::Waived, None),
            Some(Err(rej)) => (Vec::new(), RequirementVerdict::Fail, Some(rej)),
            None => (Vec::new(), RequirementVerdict::NotMeasured, None),
        },
    };

    Ok(EvaluatedRequirement {
        id,
        verdict,
        metrics,
        waiver: entry.waiver.clone(),
        waiver_rejection,
    })
}

fn release_verdict_from_counts(counts: VerdictCounts) -> ReleaseVerdict {
    if counts.fail > 0 || counts.not_measured > 0 {
        ReleaseVerdict::Rejected
    } else if counts.waived > 0 {
        ReleaseVerdict::ApprovedWithWaiver
    } else {
        ReleaseVerdict::Approved
    }
}

/// Evaluates a candidate release ledger with an explicit receipt byte limit.
pub fn evaluate_ledger_with_limit(
    input: &LedgerInput,
    receipt_limit: usize,
) -> Result<EvaluatedLedger, LedgerError> {
    validate_required_text("release_version", &input.release_version)?;
    let by_id = index_entries(&input.entries)?;

    let mut evaluated = Vec::with_capacity(REQUIREMENT_COUNT);
    let mut counts = VerdictCounts {
        pass: 0,
        waived: 0,
        fail: 0,
        not_measured: 0,
    };

    for id in RequirementId::ALL {
        let req = evaluate_requirement(id, by_id[&id], &input.release_version)?;
        match req.verdict {
            RequirementVerdict::Pass => counts.pass += 1,
            RequirementVerdict::Waived => counts.waived += 1,
            RequirementVerdict::Fail => counts.fail += 1,
            RequirementVerdict::NotMeasured => counts.not_measured += 1,
        }
        evaluated.push(req);
    }

    let release_verdict = release_verdict_from_counts(counts);
    let canonical_json = render_canonical_json(
        &input.release_version,
        release_verdict,
        counts,
        &evaluated,
        receipt_limit,
    )?;

    let mut hasher = Sha256::new();
    hasher.update(RECEIPT_DOMAIN_PREFIX.as_bytes());
    hasher.update(canonical_json.as_bytes());
    let receipt_sha256 = hasher.finalize_hex();

    Ok(EvaluatedLedger {
        release_version: input.release_version.clone(),
        release_verdict,
        counts,
        requirements: evaluated,
        canonical_json,
        receipt_sha256,
    })
}

/// Bounded UTF-8 buffer that enforces `limit` strictly before every append.
struct BoundedBuf {
    buf: String,
    limit: usize,
}

impl BoundedBuf {
    fn new(limit: usize) -> Self {
        Self {
            buf: String::new(),
            limit,
        }
    }

    fn push_str(&mut self, s: &str) -> Result<(), LedgerError> {
        let remaining = self.limit.saturating_sub(self.buf.len());
        if s.len() > remaining {
            return Err(LedgerError::ReceiptTooLarge { limit: self.limit });
        }
        self.buf.push_str(s);
        Ok(())
    }

    fn push_char(&mut self, ch: char) -> Result<(), LedgerError> {
        let mut tmp = [0u8; 4];
        let encoded = ch.encode_utf8(&mut tmp);
        self.push_str(encoded)
    }

    fn push_u64(&mut self, n: u64) -> Result<(), LedgerError> {
        let s = n.to_string();
        self.push_str(&s)
    }

    fn push_usize(&mut self, n: usize) -> Result<(), LedgerError> {
        let s = n.to_string();
        self.push_str(&s)
    }

    fn push_bool(&mut self, b: bool) -> Result<(), LedgerError> {
        self.push_str(if b { "true" } else { "false" })
    }

    fn push_json_string(&mut self, s: &str) -> Result<(), LedgerError> {
        self.push_char('"')?;
        for ch in s.chars() {
            match ch {
                '"' => self.push_str("\\\"")?,
                '\\' => self.push_str("\\\\")?,
                '\u{0008}' => self.push_str("\\b")?,
                '\u{000C}' => self.push_str("\\f")?,
                '\n' => self.push_str("\\n")?,
                '\r' => self.push_str("\\r")?,
                '\t' => self.push_str("\\t")?,
                c if is_forbidden_char(c) => {
                    let esc = format!("\\u{:04x}", c as u32);
                    self.push_str(&esc)?;
                }
                c => self.push_char(c)?,
            }
        }
        self.push_char('"')
    }

    fn into_string(self) -> String {
        self.buf
    }
}

fn render_canonical_json(
    release_version: &str,
    release_verdict: ReleaseVerdict,
    counts: VerdictCounts,
    requirements: &[EvaluatedRequirement],
    limit: usize,
) -> Result<String, LedgerError> {
    let mut out = BoundedBuf::new(limit);
    out.push_str("{\"schema\":\"ruchy-diet-spec-ledger/v1\",\"release_version\":")?;
    out.push_json_string(release_version)?;
    out.push_str(",\"release_verdict\":")?;
    out.push_json_string(release_verdict.as_str())?;
    out.push_str(",\"counts\":{\"total\":")?;
    out.push_usize(REQUIREMENT_COUNT)?;
    out.push_str(",\"pass\":")?;
    out.push_usize(counts.pass)?;
    out.push_str(",\"waived\":")?;
    out.push_usize(counts.waived)?;
    out.push_str(",\"fail\":")?;
    out.push_usize(counts.fail)?;
    out.push_str(",\"not_measured\":")?;
    out.push_usize(counts.not_measured)?;
    out.push_str("},\"requirements\":[")?;

    for (idx, req) in requirements.iter().enumerate() {
        if idx > 0 {
            out.push_char(',')?;
        }
        out.push_str("{\"id\":")?;
        out.push_json_string(req.id.as_str())?;
        out.push_str(",\"verdict\":")?;
        out.push_json_string(req.verdict.as_str())?;
        out.push_str(",\"metrics\":[")?;
        for (m_idx, metric) in req.metrics.iter().enumerate() {
            if m_idx > 0 {
                out.push_char(',')?;
            }
            match &metric.check {
                MetricCheck::Absolute {
                    name,
                    unit,
                    op,
                    actual,
                    threshold,
                } => {
                    out.push_str("{\"kind\":\"absolute\",\"name\":")?;
                    out.push_json_string(name)?;
                    out.push_str(",\"unit\":")?;
                    out.push_json_string(unit)?;
                    out.push_str(",\"op\":")?;
                    out.push_json_string(op.as_str())?;
                    out.push_str(",\"actual\":")?;
                    out.push_u64(*actual)?;
                    out.push_str(",\"threshold\":")?;
                    out.push_u64(*threshold)?;
                    out.push_str(",\"passed\":")?;
                    out.push_bool(metric.passed)?;
                    out.push_char('}')?;
                }
                MetricCheck::RatioBps {
                    name,
                    numerator,
                    denominator,
                    op,
                    target_bps,
                } => {
                    out.push_str("{\"kind\":\"ratio_bps\",\"name\":")?;
                    out.push_json_string(name)?;
                    out.push_str(",\"numerator\":")?;
                    out.push_u64(*numerator)?;
                    out.push_str(",\"denominator\":")?;
                    out.push_u64(*denominator)?;
                    out.push_str(",\"op\":")?;
                    out.push_json_string(op.as_str())?;
                    out.push_str(",\"target_bps\":")?;
                    out.push_u64(*target_bps)?;
                    out.push_str(",\"passed\":")?;
                    out.push_bool(metric.passed)?;
                    out.push_char('}')?;
                }
            }
        }
        out.push_str("],\"waiver\":")?;
        match &req.waiver {
            None => out.push_str("null")?,
            Some(w) => {
                out.push_str("{\"release_tag\":")?;
                out.push_json_string(&w.release_tag)?;
                out.push_str(",\"rationale\":")?;
                out.push_json_string(&w.rationale)?;
                out.push_str(",\"single_release_only\":")?;
                out.push_bool(w.single_release_only)?;
                out.push_char('}')?;
            }
        }
        out.push_str(",\"waiver_rejection\":")?;
        match req.waiver_rejection {
            None => out.push_str("null")?,
            Some(rej) => out.push_json_string(rej.as_str())?,
        }
        out.push_char('}')?;
    }

    out.push_str("]}")?;
    Ok(out.into_string())
}

/// Pure-Rust FIPS 180-4 SHA-256 implementation (zero dependencies, zero unsafe).
#[derive(Debug, Clone)]
pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bytes: u64,
}

const SHA256_INIT: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

impl Sha256 {
    /// Creates a new SHA-256 hasher state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: SHA256_INIT,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bytes: 0,
        }
    }

    /// Absorbs `data` into the SHA-256 state.
    pub fn update(&mut self, data: &[u8]) {
        self.total_bytes = self.total_bytes.wrapping_add(data.len() as u64);
        let mut offset = 0usize;

        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            offset += take;
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }

        while offset + 64 <= data.len() {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[offset..offset + 64]);
            self.compress(&block);
            offset += 64;
        }

        if offset < data.len() {
            let rem = data.len() - offset;
            self.buffer[..rem].copy_from_slice(&data[offset..]);
            self.buffer_len = rem;
        }
    }

    /// Finalizes the digest and returns the 32-byte hash.
    #[must_use]
    pub fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_bytes.wrapping_mul(8);

        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;

        if self.buffer_len > 56 {
            for b in &mut self.buffer[self.buffer_len..64] {
                *b = 0;
            }
            let block = self.buffer;
            self.compress(&block);
            self.buffer = [0u8; 64];
            self.buffer_len = 0;
        } else {
            for b in &mut self.buffer[self.buffer_len..56] {
                *b = 0;
            }
        }

        self.buffer[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    /// Finalizes the digest and returns a lowercase 64-character hex string.
    #[must_use]
    pub fn finalize_hex(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let bytes = self.finalize();
        let mut out = String::with_capacity(64);
        for b in bytes {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
        out
    }

    /// Computes the lowercase hex SHA-256 digest of a byte slice in one shot.
    #[must_use]
    pub fn digest_hex(data: &[u8]) -> String {
        let mut hasher = Self::new();
        hasher.update(data);
        hasher.finalize_hex()
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let j = i * 4;
            *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

/// Summary of one evaluated golden scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioReport {
    /// Scenario identifier.
    pub name: &'static str,
    /// Evaluated ledger.
    pub ledger: EvaluatedLedger,
}

/// Frozen expectation for a built-in golden compliance scenario.
struct GoldenExpectation {
    name: &'static str,
    verdict: ReleaseVerdict,
    counts: VerdictCounts,
    sha256: &'static str,
}

/// Frozen golden expectations verified by [`verify_all`].
const GOLDEN_EXPECTATIONS: [GoldenExpectation; 4] = [
    GoldenExpectation {
        name: "v5.22.0-all-pass",
        verdict: ReleaseVerdict::Approved,
        counts: VerdictCounts {
            pass: 13,
            waived: 0,
            fail: 0,
            not_measured: 0,
        },
        sha256: "936b46c370dd6be2a2fcd853f4b77ee6fc0c3b84e8c2a46bd7cec1065b95c920",
    },
    GoldenExpectation {
        name: "v5.21.0-r4-track2-waived",
        verdict: ReleaseVerdict::ApprovedWithWaiver,
        counts: VerdictCounts {
            pass: 12,
            waived: 1,
            fail: 0,
            not_measured: 0,
        },
        sha256: "c236e84499eabad1480f97a0a5f425d49bb043699b5bec847106040b5593f642",
    },
    GoldenExpectation {
        name: "v5.22.0-expired-waiver-rejected",
        verdict: ReleaseVerdict::Rejected,
        counts: VerdictCounts {
            pass: 12,
            waived: 0,
            fail: 1,
            not_measured: 0,
        },
        sha256: "983bccdc9065823fbcf3cacce4dee7bf00f18a8fef9f9ee5de5311eceabc40cf",
    },
    GoldenExpectation {
        name: "v5.22.0-not-measured-rejected",
        verdict: ReleaseVerdict::Rejected,
        counts: VerdictCounts {
            pass: 12,
            waived: 0,
            fail: 0,
            not_measured: 1,
        },
        sha256: "8050f14d0d293b3e9dfeb1e398dc4be6e1d18badf26e35e8506806d4ee024e8d",
    },
];

/// Builds a baseline all-passing `R1`..`R13` ledger for a given release version.
#[must_use]
pub fn baseline_passing_entries() -> Vec<RequirementEntry> {
    vec![
        RequirementEntry::measured(
            RequirementId::R1,
            vec![MetricCheck::absolute(
                "third_party_crates",
                "crates",
                ComparisonOp::AtMost,
                0,
                0,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R2,
            vec![MetricCheck::ratio_bps(
                "prelude_pass_rate",
                42,
                42,
                ComparisonOp::AtLeast,
                10_000,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R3,
            vec![MetricCheck::ratio_bps(
                "min_edit_to_result_speedup",
                180,
                100,
                ComparisonOp::GreaterThan,
                10_000,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R4,
            vec![
                MetricCheck::ratio_bps(
                    "track1_geomean_speedup",
                    1_008,
                    1_000,
                    ComparisonOp::AtLeast,
                    9_960,
                ),
                MetricCheck::ratio_bps(
                    "track2_geomean_speedup",
                    1_025,
                    1_000,
                    ComparisonOp::AtLeast,
                    10_200,
                ),
                MetricCheck::ratio_bps(
                    "slowest_program_speedup",
                    998,
                    1_000,
                    ComparisonOp::AtLeast,
                    9_700,
                ),
            ],
        ),
        RequirementEntry::measured(
            RequirementId::R5,
            vec![
                MetricCheck::absolute(
                    "jit_codegen_ops_per_sec",
                    "ops_per_sec",
                    ComparisonOp::AtLeast,
                    5_500_000,
                    1_000_000,
                ),
                MetricCheck::absolute(
                    "jit_hello_startup_us",
                    "us",
                    ComparisonOp::AtMost,
                    590,
                    10_000,
                ),
                MetricCheck::ratio_bps(
                    "jit_steady_state_speedup",
                    733,
                    100,
                    ComparisonOp::AtLeast,
                    30_000,
                ),
            ],
        ),
        RequirementEntry::measured(
            RequirementId::R6,
            vec![
                MetricCheck::absolute(
                    "core_grammar_productions",
                    "productions",
                    ComparisonOp::AtMost,
                    54,
                    60,
                ),
                MetricCheck::ratio_bps(
                    "corpus_token_reduction",
                    38,
                    100,
                    ComparisonOp::AtLeast,
                    3_000,
                ),
            ],
        ),
        RequirementEntry::measured(
            RequirementId::R7,
            vec![MetricCheck::ratio_bps(
                "wasm_pure_corpus_parity",
                64,
                64,
                ComparisonOp::Equal,
                10_000,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R8,
            vec![MetricCheck::absolute(
                "mcp_concurrent_requests_passed",
                "requests",
                ComparisonOp::AtLeast,
                32,
                32,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R9,
            vec![MetricCheck::absolute(
                "unproven_unsafe_blocks",
                "blocks",
                ComparisonOp::AtMost,
                0,
                0,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R10,
            vec![MetricCheck::absolute(
                "strict_benchmark_fallbacks",
                "fallbacks",
                ComparisonOp::AtMost,
                0,
                0,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R11,
            vec![MetricCheck::ratio_bps(
                "secret_negative_suite_rejected",
                24,
                24,
                ComparisonOp::Equal,
                10_000,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R12,
            vec![MetricCheck::ratio_bps(
                "three_skin_ir_parity",
                8,
                8,
                ComparisonOp::Equal,
                10_000,
            )],
        ),
        RequirementEntry::measured(
            RequirementId::R13,
            vec![
                MetricCheck::ratio_bps(
                    "release_build_wall_ratio",
                    32,
                    370,
                    ComparisonOp::AtMost,
                    1_000,
                ),
                MetricCheck::ratio_bps(
                    "release_build_rss_ratio",
                    180,
                    1_960,
                    ComparisonOp::AtMost,
                    1_000,
                ),
            ],
        ),
    ]
}

fn build_golden_inputs() -> Vec<(&'static str, LedgerInput)> {
    // 1. All 13 requirements pass -> Approved.
    let all_pass = LedgerInput {
        release_version: "v5.22.0".to_string(),
        entries: baseline_passing_entries(),
    };

    // 2. R4 track 2 at 1.008x vs 1.020x target, validly waived for v5.21.0 only -> ApprovedWithWaiver.
    let mut r4_waived_entries = baseline_passing_entries();
    r4_waived_entries[3] = RequirementEntry::measured(
        RequirementId::R4,
        vec![
            MetricCheck::ratio_bps(
                "track1_geomean_speedup",
                1_008,
                1_000,
                ComparisonOp::AtLeast,
                9_960,
            ),
            MetricCheck::ratio_bps(
                "track2_geomean_speedup",
                1_008,
                1_000,
                ComparisonOp::AtLeast,
                10_200,
            ),
            MetricCheck::ratio_bps(
                "slowest_program_speedup",
                998,
                1_000,
                ComparisonOp::AtLeast,
                9_700,
            ),
        ],
    )
    .with_waiver(Waiver::new(
        "v5.21.0",
        "Owner waived R4 track 2 for v5.21.0 only (#433); release does not claim track 2 win.",
        true,
    ));
    let r4_waived = LedgerInput {
        release_version: "v5.21.0".to_string(),
        entries: r4_waived_entries.clone(),
    };

    // 3. Same v5.21.0 waiver carried over into v5.22.0 -> expired/cross-release -> Fail -> Rejected.
    let expired_waiver = LedgerInput {
        release_version: "v5.22.0".to_string(),
        entries: r4_waived_entries,
    };

    // 4. R13 unmeasured without waiver -> NotMeasured -> Rejected.
    let mut not_measured_entries = baseline_passing_entries();
    not_measured_entries[12] = RequirementEntry::not_measured(RequirementId::R13);
    let not_measured = LedgerInput {
        release_version: "v5.22.0".to_string(),
        entries: not_measured_entries,
    };

    vec![
        ("v5.22.0-all-pass", all_pass),
        ("v5.21.0-r4-track2-waived", r4_waived),
        ("v5.22.0-expired-waiver-rejected", expired_waiver),
        ("v5.22.0-not-measured-rejected", not_measured),
    ]
}

/// Evaluates all built-in golden scenarios without asserting frozen digests.
pub fn evaluate_golden_scenarios() -> Result<Vec<ScenarioReport>, LedgerError> {
    let inputs = build_golden_inputs();
    let mut reports = Vec::with_capacity(inputs.len());
    for (name, input) in inputs {
        let ledger = evaluate_ledger(&input)?;
        reports.push(ScenarioReport { name, ledger });
    }
    Ok(reports)
}

fn verify_golden_scenario(
    report: &ScenarioReport,
    expected: &GoldenExpectation,
) -> Result<(), LedgerError> {
    if report.name != expected.name {
        return Err(LedgerError::GoldenMismatch {
            scenario: expected.name,
            detail: format!("scenario name mismatch: got {}", report.name),
        });
    }
    if report.ledger.release_verdict() != expected.verdict {
        return Err(LedgerError::GoldenMismatch {
            scenario: expected.name,
            detail: format!(
                "expected verdict {}, got {}",
                expected.verdict,
                report.ledger.release_verdict()
            ),
        });
    }
    if report.ledger.counts() != expected.counts {
        return Err(LedgerError::GoldenMismatch {
            scenario: expected.name,
            detail: format!(
                "expected counts {:?}, got {:?}",
                expected.counts,
                report.ledger.counts()
            ),
        });
    }
    if report.ledger.receipt_sha256() != expected.sha256 {
        return Err(LedgerError::GoldenMismatch {
            scenario: expected.name,
            detail: format!(
                "expected sha256 {}, got {}",
                expected.sha256,
                report.ledger.receipt_sha256()
            ),
        });
    }
    Ok(())
}

/// Verifies all built-in golden scenarios against their frozen verdicts, counts, and SHA-256 digests.
pub fn verify_all() -> Result<Vec<ScenarioReport>, LedgerError> {
    let reports = evaluate_golden_scenarios()?;
    if reports.len() != GOLDEN_EXPECTATIONS.len() {
        return Err(LedgerError::GoldenMismatch {
            scenario: "suite",
            detail: format!(
                "expected {} scenarios, got {}",
                GOLDEN_EXPECTATIONS.len(),
                reports.len()
            ),
        });
    }

    for (report, expected) in reports.iter().zip(GOLDEN_EXPECTATIONS.iter()) {
        verify_golden_scenario(report, expected)?;
    }

    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_valid_requirement_ids_and_rejects_invalid() {
        for (idx, expected) in RequirementId::ALL.iter().enumerate() {
            let label = format!("R{}", idx + 1);
            assert_eq!(RequirementId::parse(&label), Ok(*expected));
            assert_eq!(expected.as_str(), label);
        }
        for bad in ["", "R0", "R14", "R01", "r1", "R1 ", " R1", "X1"] {
            assert!(
                matches!(
                    RequirementId::parse(bad),
                    Err(LedgerError::InvalidRequirementId(_))
                ),
                "expected invalid requirement id for {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_duplicate_requirement_entries() {
        let mut entries = baseline_passing_entries();
        entries.push(RequirementEntry::measured(
            RequirementId::R1,
            vec![MetricCheck::absolute(
                "third_party_crates",
                "crates",
                ComparisonOp::AtMost,
                0,
                0,
            )],
        ));
        let input = LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        };
        assert_eq!(
            evaluate_ledger(&input),
            Err(LedgerError::DuplicateRequirement(RequirementId::R1))
        );
    }

    #[test]
    fn rejects_missing_requirement_entries() {
        let mut entries = baseline_passing_entries();
        entries.remove(12); // R13
        entries.remove(0); // R1
        let input = LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        };
        assert_eq!(
            evaluate_ledger(&input),
            Err(LedgerError::MissingRequirements(vec![
                RequirementId::R1,
                RequirementId::R13
            ]))
        );
    }

    #[test]
    fn input_order_independence_yields_identical_receipt_and_digest() {
        let forward = LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: baseline_passing_entries(),
        };
        let mut reversed_entries = baseline_passing_entries();
        reversed_entries.reverse();
        let reversed = LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: reversed_entries,
        };

        let eval_fwd = evaluate_ledger(&forward).expect("forward should evaluate");
        let eval_rev = evaluate_ledger(&reversed).expect("reversed should evaluate");

        assert_eq!(eval_fwd.canonical_json(), eval_rev.canonical_json());
        assert_eq!(eval_fwd.receipt_sha256(), eval_rev.receipt_sha256());
        assert_eq!(eval_fwd.release_verdict(), ReleaseVerdict::Approved);
    }

    #[test]
    fn exact_ratio_bps_cross_multiplication_avoids_float_hazards() {
        // 996 / 1000 == 9960 bps (exact boundary for AtLeast 9960).
        let mut entries = baseline_passing_entries();
        entries[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::ratio_bps(
                "exact_boundary",
                996,
                1_000,
                ComparisonOp::AtLeast,
                9_960,
            )],
        );
        let pass_ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect("exact boundary should pass");
        assert_eq!(pass_ledger.release_verdict(), ReleaseVerdict::Approved);

        // 1 / 3 vs 3334 bps: 10_000 < 10_002 -> must fail AtLeast 3334.
        let mut entries_fail = baseline_passing_entries();
        entries_fail[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::ratio_bps(
                "one_third_below_3334",
                1,
                3,
                ComparisonOp::AtLeast,
                3_334,
            )],
        );
        let fail_ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: entries_fail,
        })
        .expect("ratio comparison should evaluate");
        assert_eq!(fail_ledger.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(
            fail_ledger.requirements()[3].verdict,
            RequirementVerdict::Fail
        );
    }

    #[test]
    fn rejects_zero_denominator_in_ratio_bps() {
        let mut entries = baseline_passing_entries();
        entries[1] = RequirementEntry::measured(
            RequirementId::R2,
            vec![MetricCheck::ratio_bps(
                "bad_ratio",
                1,
                0,
                ComparisonOp::AtLeast,
                10_000,
            )],
        );
        let err = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect_err("zero denominator must fail closed");
        assert_eq!(
            err,
            LedgerError::ZeroDenominator {
                requirement: RequirementId::R2,
                metric: "bad_ratio".to_string()
            }
        );
    }

    #[test]
    fn rejects_empty_metrics_for_measured_requirement() {
        let mut entries = baseline_passing_entries();
        entries[0] = RequirementEntry::measured(RequirementId::R1, Vec::new());
        let err = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect_err("empty metrics must fail closed");
        assert_eq!(err, LedgerError::EmptyMetrics(RequirementId::R1));
    }

    #[test]
    fn rejects_too_many_metrics_per_requirement() {
        let mut entries = baseline_passing_entries();
        let many = (0..=MAX_METRICS_PER_REQUIREMENT)
            .map(|i| MetricCheck::absolute(format!("m{i}"), "count", ComparisonOp::AtMost, 0, 0))
            .collect();
        entries[0] = RequirementEntry::measured(RequirementId::R1, many);
        let err = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect_err("excess metrics must fail closed");
        assert_eq!(
            err,
            LedgerError::TooManyMetrics {
                requirement: RequirementId::R1,
                count: MAX_METRICS_PER_REQUIREMENT + 1,
                limit: MAX_METRICS_PER_REQUIREMENT
            }
        );
    }

    #[test]
    fn valid_single_release_waiver_yields_approved_with_waiver() {
        let mut entries = baseline_passing_entries();
        entries[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::ratio_bps(
                "track2_geomean_speedup",
                1_008,
                1_000,
                ComparisonOp::AtLeast,
                10_200,
            )],
        )
        .with_waiver(Waiver::new(
            "v5.21.0",
            "Owner waived R4 track 2 for v5.21.0 only.",
            true,
        ));
        let ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.21.0".to_string(),
            entries,
        })
        .expect("valid waiver should evaluate");

        assert_eq!(ledger.release_verdict(), ReleaseVerdict::ApprovedWithWaiver);
        assert_eq!(ledger.requirements()[3].verdict, RequirementVerdict::Waived);
        assert_eq!(ledger.requirements()[3].waiver_rejection, None);
        assert_eq!(
            ledger.counts(),
            VerdictCounts {
                pass: 12,
                waived: 1,
                fail: 0,
                not_measured: 0,
            }
        );
    }

    #[test]
    fn rejects_cross_release_waiver_as_fail() {
        let mut entries = baseline_passing_entries();
        entries[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::ratio_bps(
                "track2_geomean_speedup",
                1_008,
                1_000,
                ComparisonOp::AtLeast,
                10_200,
            )],
        )
        .with_waiver(Waiver::new("v5.21.0", "Waived for v5.21.0 only.", true));

        let ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect("cross-release waiver should evaluate to Rejected");

        assert_eq!(ledger.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(ledger.requirements()[3].verdict, RequirementVerdict::Fail);
        assert_eq!(
            ledger.requirements()[3].waiver_rejection,
            Some(WaiverRejection::CrossReleaseOrExpired)
        );
    }

    #[test]
    fn rejects_standing_non_single_release_waiver_as_fail() {
        let mut entries = baseline_passing_entries();
        entries[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::ratio_bps(
                "track2_geomean_speedup",
                1_008,
                1_000,
                ComparisonOp::AtLeast,
                10_200,
            )],
        )
        .with_waiver(Waiver::new("v5.22.0", "Standing waiver attempt.", false));

        let ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect("non-single-release waiver should evaluate to Rejected");

        assert_eq!(ledger.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(ledger.requirements()[3].verdict, RequirementVerdict::Fail);
        assert_eq!(
            ledger.requirements()[3].waiver_rejection,
            Some(WaiverRejection::NotSingleReleaseOnly)
        );
    }

    #[test]
    fn rejects_empty_rationale_or_empty_release_tag_waiver_as_fail() {
        let mut entries_empty_rationale = baseline_passing_entries();
        entries_empty_rationale[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::absolute("x", "u", ComparisonOp::AtMost, 2, 1)],
        )
        .with_waiver(Waiver::new("v5.22.0", "   ", true));
        let l1 = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: entries_empty_rationale,
        })
        .expect("empty rationale waiver should evaluate to Rejected");
        assert_eq!(l1.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(l1.requirements()[3].verdict, RequirementVerdict::Fail);
        assert_eq!(
            l1.requirements()[3].waiver_rejection,
            Some(WaiverRejection::EmptyRationale)
        );

        let mut entries_empty_tag = baseline_passing_entries();
        entries_empty_tag[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::absolute("x", "u", ComparisonOp::AtMost, 2, 1)],
        )
        .with_waiver(Waiver::new("", "Has rationale", true));
        let l2 = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: entries_empty_tag,
        })
        .expect("empty tag waiver should evaluate to Rejected");
        assert_eq!(l2.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(l2.requirements()[3].verdict, RequirementVerdict::Fail);
        assert_eq!(
            l2.requirements()[3].waiver_rejection,
            Some(WaiverRejection::EmptyReleaseTag)
        );
    }

    #[test]
    fn invalid_waiver_on_passing_requirement_still_fails_closed() {
        let mut entries = baseline_passing_entries();
        entries[0] = entries[0]
            .clone()
            .with_waiver(Waiver::new("v5.21.0", "Stale waiver", true));
        let ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect("stale waiver on passing requirement should fail closed");
        assert_eq!(ledger.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(ledger.requirements()[0].verdict, RequirementVerdict::Fail);
        assert_eq!(
            ledger.requirements()[0].waiver_rejection,
            Some(WaiverRejection::CrossReleaseOrExpired)
        );
    }

    #[test]
    fn not_measured_without_waiver_rejects_and_with_valid_waiver_waives() {
        let mut entries = baseline_passing_entries();
        entries[12] = RequirementEntry::not_measured(RequirementId::R13);
        let rejected = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: entries.clone(),
        })
        .expect("not measured should evaluate");
        assert_eq!(rejected.release_verdict(), ReleaseVerdict::Rejected);
        assert_eq!(
            rejected.requirements()[12].verdict,
            RequirementVerdict::NotMeasured
        );

        entries[12] = RequirementEntry::not_measured(RequirementId::R13).with_waiver(Waiver::new(
            "v5.22.0",
            "Build host maintenance window; waived for v5.22.0 only.",
            true,
        ));
        let waived = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect("waived not-measured should evaluate");
        assert_eq!(waived.release_verdict(), ReleaseVerdict::ApprovedWithWaiver);
        assert_eq!(
            waived.requirements()[12].verdict,
            RequirementVerdict::Waived
        );
    }

    #[test]
    fn rejects_c0_del_c1_ls_ps_and_bidi_control_characters() {
        let bad_chars = [
            ('\u{0000}', 0x0000),
            ('\u{000A}', 0x000A),
            ('\u{007F}', 0x007F),
            ('\u{0085}', 0x0085),
            ('\u{2028}', 0x2028),
            ('\u{2029}', 0x2029),
            ('\u{202E}', 0x202E),
            ('\u{2066}', 0x2066),
            ('\u{061C}', 0x061C),
        ];
        for (ch, expected_cp) in bad_chars {
            let input = LedgerInput {
                release_version: format!("v5.22.0{ch}"),
                entries: baseline_passing_entries(),
            };
            let err = evaluate_ledger(&input).expect_err("forbidden char must be rejected");
            assert_eq!(
                err,
                LedgerError::ForbiddenCharacter {
                    field: "release_version",
                    code_point: expected_cp
                }
            );
        }
    }

    #[test]
    fn bounded_receipt_rejects_overflow_before_append() {
        let input = LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries: baseline_passing_entries(),
        };
        let full = evaluate_ledger(&input).expect("default limit should succeed");
        let exact_len = full.canonical_json().len();
        assert!(exact_len <= MAX_RECEIPT_BYTES);

        // Exact length succeeds.
        let exact = evaluate_ledger_with_limit(&input, exact_len)
            .expect("exact receipt limit should succeed");
        assert_eq!(exact.receipt_sha256(), full.receipt_sha256());

        // One byte smaller fails closed.
        let err = evaluate_ledger_with_limit(&input, exact_len - 1)
            .expect_err("one byte below receipt length must fail");
        assert_eq!(
            err,
            LedgerError::ReceiptTooLarge {
                limit: exact_len - 1
            }
        );
    }

    #[test]
    fn sha256_matches_fips_180_4_test_vectors() {
        assert_eq!(
            Sha256::digest_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            Sha256::digest_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            Sha256::digest_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            Sha256::digest_hex(
                b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
            ),
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
        );
    }

    #[test]
    fn comparison_ops_and_string_length_limits_enforced() {
        assert!(ComparisonOp::AtMost.eval_u128(10, 10));
        assert!(!ComparisonOp::AtMost.eval_u128(11, 10));
        assert!(ComparisonOp::AtLeast.eval_u128(10, 10));
        assert!(!ComparisonOp::AtLeast.eval_u128(9, 10));
        assert!(ComparisonOp::GreaterThan.eval_u128(11, 10));
        assert!(!ComparisonOp::GreaterThan.eval_u128(10, 10));
        assert!(ComparisonOp::Equal.eval_u128(10, 10));
        assert!(!ComparisonOp::Equal.eval_u128(9, 10));

        let too_long = "a".repeat(MAX_STRING_BYTES + 1);
        let err = evaluate_ledger(&LedgerInput {
            release_version: too_long,
            entries: baseline_passing_entries(),
        })
        .expect_err("overlong string must be rejected");
        assert_eq!(
            err,
            LedgerError::FieldTooLong {
                field: "release_version",
                len: MAX_STRING_BYTES + 1,
                limit: MAX_STRING_BYTES
            }
        );
    }

    #[test]
    fn escapes_quotes_and_backslashes_in_canonical_json() {
        let mut entries = baseline_passing_entries();
        entries[3] = RequirementEntry::measured(
            RequirementId::R4,
            vec![MetricCheck::absolute("m", "u", ComparisonOp::AtMost, 2, 1)],
        )
        .with_waiver(Waiver::new(
            "v5.22.0",
            r#"Owner approved "track 2" exception (path C:\tmp)."#,
            true,
        ));
        let ledger = evaluate_ledger(&LedgerInput {
            release_version: "v5.22.0".to_string(),
            entries,
        })
        .expect("escaped json should succeed");
        assert!(ledger
            .canonical_json()
            .contains(r#"\"track 2\" exception (path C:\\tmp)."#));
    }

    #[test]
    fn verify_all_golden_scenarios_pass() {
        let reports = verify_all().expect("frozen golden scenarios must verify");
        assert_eq!(reports.len(), 4);
        assert_eq!(
            reports[0].ledger.release_verdict(),
            ReleaseVerdict::Approved
        );
        assert_eq!(
            reports[1].ledger.release_verdict(),
            ReleaseVerdict::ApprovedWithWaiver
        );
        assert_eq!(
            reports[2].ledger.release_verdict(),
            ReleaseVerdict::Rejected
        );
        assert_eq!(
            reports[3].ledger.release_verdict(),
            ReleaseVerdict::Rejected
        );
    }
}
