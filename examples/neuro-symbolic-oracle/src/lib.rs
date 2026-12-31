//! Deterministic dual-channel neuro-symbolic oracle reward bridge uniting
//! Ruchy compiler error-oracle diagnostics and CoT/sealed-eval outcomes with
//! SHACL `ValidationReport` conformance and severity weights.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeSet;
use std::fmt;

/// Basis-point scale representing 100.00%.
pub const BPS_SCALE: u32 = 10_000;

/// Schema version embedded in canonical JSON receipts.
pub const SCHEMA_VERSION: u32 = 1;

/// Domain separation tag prefixed to the canonical payload before SHA-256 hashing.
pub const DOMAIN_TAG: &str = "ruchy.neuro-symbolic-oracle.receipt.v1";

/// Maximum byte length of any ASCII-safe identifier.
pub const MAX_ID_LEN: usize = 128;

/// Maximum byte length of any validated text message.
pub const MAX_MESSAGE_LEN: usize = 256;

/// Maximum number of compiler diagnostics accepted in a single report.
pub const MAX_DIAGNOSTICS: usize = 256;

/// Maximum number of evaluation task outcomes accepted in a single report.
pub const MAX_EVAL_TASKS: usize = 256;

/// Maximum number of SHACL validation results accepted in a single report.
pub const MAX_SHACL_RESULTS: usize = 256;

/// Maximum byte length of any rendered JSON receipt, checked before every append.
pub const MAX_REPORT_BYTES: usize = 65_536;

/// Errors returned by input validation, reward computation, rendering, or golden verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OracleError {
    /// An identifier field was empty.
    EmptyIdentifier {
        /// Name of the field that failed validation.
        field: &'static str,
    },
    /// An identifier exceeded `MAX_ID_LEN`.
    IdentifierTooLong {
        /// Name of the field that failed validation.
        field: &'static str,
        /// Observed byte length.
        len: usize,
        /// Maximum permitted byte length.
        max: usize,
    },
    /// An identifier contained a character outside the ASCII-safe allowlist.
    InvalidIdentifierChar {
        /// Name of the field that failed validation.
        field: &'static str,
        /// Offending character.
        ch: char,
    },
    /// A text message exceeded `MAX_MESSAGE_LEN`.
    MessageTooLong {
        /// Name of the field that failed validation.
        field: &'static str,
        /// Observed byte length.
        len: usize,
        /// Maximum permitted byte length.
        max: usize,
    },
    /// A text field contained a forbidden control, separator, or bidi character.
    UnsafeTextChar {
        /// Name of the field that failed validation.
        field: &'static str,
        /// Unicode scalar value of the offending character.
        codepoint: u32,
    },
    /// A duplicate identifier was encountered where uniqueness is required.
    DuplicateIdentifier {
        /// Name of the field with the duplicate.
        field: &'static str,
        /// Duplicate identifier value.
        id: String,
    },
    /// A collection exceeded its maximum permitted record count.
    RecordLimitExceeded {
        /// Record collection kind.
        kind: &'static str,
        /// Observed count.
        count: usize,
        /// Maximum permitted count.
        max: usize,
    },
    /// Anti-vacuity violation: the evaluation task suite was empty.
    EmptyEvalSuite,
    /// A basis-point value exceeded `BPS_SCALE` (`10_000`).
    InvalidBps {
        /// Name of the field.
        field: &'static str,
        /// Out-of-range value.
        value: u32,
    },
    /// Channel weights did not sum to `BPS_SCALE` (`10_000`).
    InvalidWeightSum {
        /// Actual sum of weights.
        sum: u32,
        /// Expected sum (`10_000`).
        expected: u32,
    },
    /// Checked integer arithmetic overflowed.
    ArithmeticOverflow {
        /// Operation context.
        context: &'static str,
    },
    /// Rendered JSON receipt would exceed `MAX_REPORT_BYTES`.
    ReportTooLarge {
        /// Configured byte limit.
        limit: usize,
    },
    /// A golden fixture digest did not match its frozen SHA-256 expectation.
    DigestMismatch {
        /// Fixture name.
        fixture: String,
        /// Frozen expected hex digest.
        expected: String,
        /// Computed hex digest.
        actual: String,
    },
    /// A golden fixture verdict or reward did not match its frozen expectation.
    FixtureExpectationFailed {
        /// Fixture name.
        fixture: String,
        /// Human-readable mismatch description.
        detail: String,
    },
}

impl fmt::Display for OracleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier { field } => write!(f, "empty identifier for field '{field}'"),
            Self::IdentifierTooLong { field, len, max } => {
                write!(f, "identifier '{field}' too long ({len} bytes > max {max})")
            }
            Self::InvalidIdentifierChar { field, ch } => {
                write!(
                    f,
                    "invalid character U+{:04X} in identifier '{field}'",
                    *ch as u32
                )
            }
            Self::MessageTooLong { field, len, max } => {
                write!(f, "message '{field}' too long ({len} bytes > max {max})")
            }
            Self::UnsafeTextChar { field, codepoint } => {
                write!(
                    f,
                    "forbidden character U+{codepoint:04X} in text field '{field}'"
                )
            }
            Self::DuplicateIdentifier { field, id } => {
                write!(f, "duplicate identifier '{id}' in field '{field}'")
            }
            Self::RecordLimitExceeded { kind, count, max } => {
                write!(f, "record limit exceeded for {kind} ({count} > max {max})")
            }
            Self::EmptyEvalSuite => write!(f, "evaluation task suite must not be empty"),
            Self::InvalidBps { field, value } => {
                write!(
                    f,
                    "basis-point field '{field}' out of range: {value} > {BPS_SCALE}"
                )
            }
            Self::InvalidWeightSum { sum, expected } => {
                write!(f, "reward weights sum to {sum}, expected {expected}")
            }
            Self::ArithmeticOverflow { context } => {
                write!(f, "checked integer overflow during {context}")
            }
            Self::ReportTooLarge { limit } => {
                write!(f, "rendered report exceeds MAX_REPORT_BYTES ({limit})")
            }
            Self::DigestMismatch {
                fixture,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "golden fixture '{fixture}' digest mismatch: expected {expected}, got {actual}"
                )
            }
            Self::FixtureExpectationFailed { fixture, detail } => {
                write!(f, "golden fixture '{fixture}' expectation failed: {detail}")
            }
        }
    }
}

impl std::error::Error for OracleError {}

/// Returns `true` if `ch` is a forbidden control, separator, or Unicode bidi character.
///
/// Rejects C0 (`U+0000..=U+001F`), DEL (`U+007F`), C1 (`U+0080..=U+009F`),
/// Unicode line/paragraph separators (`U+2028`, `U+2029`), and Unicode
/// bidirectional formatting characters (`U+061C`, `U+200E`, `U+200F`,
/// `U+202A..=U+202E`, `U+2066..=U+2069`).
#[must_use]
pub fn is_forbidden_char(ch: char) -> bool {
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

/// Validates a non-empty ASCII-safe identifier (`[A-Za-z0-9_.:/-]`, length `1..=MAX_ID_LEN`).
///
/// # Errors
///
/// Returns an [`OracleError`] if `value` is empty, exceeds `MAX_ID_LEN`, or
/// contains any character outside the ASCII-safe identifier allowlist.
pub fn validate_identifier(field: &'static str, value: &str) -> Result<(), OracleError> {
    if value.is_empty() {
        return Err(OracleError::EmptyIdentifier { field });
    }
    if value.len() > MAX_ID_LEN {
        return Err(OracleError::IdentifierTooLong {
            field,
            len: value.len(),
            max: MAX_ID_LEN,
        });
    }
    for ch in value.chars() {
        if is_forbidden_char(ch)
            || !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ':' | '/'))
        {
            return Err(OracleError::InvalidIdentifierChar { field, ch });
        }
    }
    Ok(())
}

/// Validates a text field against `MAX_MESSAGE_LEN` and forbidden C0/DEL/C1/LS/PS/Bidi characters.
///
/// # Errors
///
/// Returns an [`OracleError`] if `value` exceeds `MAX_MESSAGE_LEN` or contains
/// any forbidden control, separator, or bidi character.
pub fn validate_text(field: &'static str, value: &str) -> Result<(), OracleError> {
    if value.len() > MAX_MESSAGE_LEN {
        return Err(OracleError::MessageTooLong {
            field,
            len: value.len(),
            max: MAX_MESSAGE_LEN,
        });
    }
    for ch in value.chars() {
        if is_forbidden_char(ch) {
            return Err(OracleError::UnsafeTextChar {
                field,
                codepoint: ch as u32,
            });
        }
    }
    Ok(())
}

fn validate_bps(field: &'static str, value: u32) -> Result<(), OracleError> {
    if value > BPS_SCALE {
        return Err(OracleError::InvalidBps { field, value });
    }
    Ok(())
}

/// Severity of a Ruchy compiler error-oracle diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticSeverity {
    /// Informational compiler note.
    Note,
    /// Compiler warning.
    Warning,
    /// Compiler error.
    Error,
}

impl DiagnosticSeverity {
    /// Canonical lowercase label for JSON receipts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

/// Single diagnostic emitted by the Ruchy compiler error-oracle channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleDiagnostic {
    /// Compiler diagnostic code (e.g. `E0308`).
    pub code: String,
    /// Classifier category (e.g. `type_mismatch`).
    pub category: String,
    /// Diagnostic severity.
    pub severity: DiagnosticSeverity,
    /// Classifier confidence in basis points (`0..=10_000`).
    pub confidence_bps: u32,
    /// Whether the oracle's suggested fix was applied and verified.
    pub fix_applied: bool,
}

/// Outcome for a single sealed-evaluation / CoT task in the Ruchy channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalTaskOutcome {
    /// Unique ASCII-safe task identifier.
    pub task_id: String,
    /// Whether the task was judged by the sealed evaluator (`false` fails closed).
    pub judged: bool,
    /// Whether the candidate passed functional verification.
    pub passed: bool,
    /// Whether the Chain-of-Thought proof steps passed symbolic verification.
    pub cot_verified: bool,
    /// Whether cross-split contamination was detected (`true` fails closed).
    pub contaminated: bool,
    /// Normalized speedup score in basis points (`0..=10_000`).
    pub speedup_bps: u32,
}

/// Ruchy error-oracle and CoT/sealed-evaluation channel report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuchyChannelReport {
    /// Compiler error-oracle diagnostics (bounded by `MAX_DIAGNOSTICS`).
    pub diagnostics: Vec<OracleDiagnostic>,
    /// Sealed-eval and CoT task outcomes (non-empty, bounded by `MAX_EVAL_TASKS`).
    pub eval_tasks: Vec<EvalTaskOutcome>,
}

/// SHACL validation result severity (`sh:Info`, `sh:Warning`, `sh:Violation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ShaclSeverity {
    /// Informational SHACL finding (`sh:Info`).
    Info,
    /// Non-blocking SHACL warning (`sh:Warning`).
    Warning,
    /// Blocking SHACL constraint violation (`sh:Violation`, fails closed).
    Violation,
}

impl ShaclSeverity {
    /// Canonical SHACL IRI short form.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "sh:Info",
            Self::Warning => "sh:Warning",
            Self::Violation => "sh:Violation",
        }
    }
}

/// Single entry inside a SHACL `ValidationReport`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShaclResult {
    /// Source SHACL shape identifier (e.g. `sh:ContractShape`).
    pub shape_id: String,
    /// Focus node identifier (e.g. `ruchy:fn/solve`).
    pub focus_node: String,
    /// SHACL severity level.
    pub severity: ShaclSeverity,
    /// Validated diagnostic message (no control/separator/bidi characters).
    pub message: String,
}

/// SHACL `ValidationReport` channel input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationReport {
    /// Top-level `sh:conforms` boolean (`false` fails closed).
    pub conforms: bool,
    /// Individual SHACL validation results (bounded by `MAX_SHACL_RESULTS`).
    pub results: Vec<ShaclResult>,
}

/// Fixed-point basis-point (`0..=10_000`) channel weights and severity penalties.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RewardWeights {
    /// Weight assigned to sealed-eval pass rate (`0..=10_000`).
    pub eval_pass_weight_bps: u32,
    /// Weight assigned to CoT symbolic verification rate (`0..=10_000`).
    pub cot_weight_bps: u32,
    /// Weight assigned to mean speedup score (`0..=10_000`).
    pub speedup_weight_bps: u32,
    /// Weight assigned to SHACL conformance score (`0..=10_000`).
    pub shacl_weight_bps: u32,
    /// Penalty per `sh:Warning` subtracted from the SHACL channel score (`0..=10_000`).
    pub shacl_warning_penalty_bps: u32,
    /// Penalty per `sh:Info` subtracted from the SHACL channel score (`0..=10_000`).
    pub shacl_info_penalty_bps: u32,
    /// Base penalty per unresolved Ruchy diagnostic `Error` (`0..=10_000`).
    pub diag_error_penalty_bps: u32,
    /// Base penalty per unresolved Ruchy diagnostic `Warning` (`0..=10_000`).
    pub diag_warning_penalty_bps: u32,
    /// Base penalty per unresolved Ruchy diagnostic `Note` (`0..=10_000`).
    pub diag_note_penalty_bps: u32,
}

impl Default for RewardWeights {
    fn default() -> Self {
        Self {
            eval_pass_weight_bps: 5_000,
            cot_weight_bps: 2_000,
            speedup_weight_bps: 1_000,
            shacl_weight_bps: 2_000,
            shacl_warning_penalty_bps: 500,
            shacl_info_penalty_bps: 100,
            diag_error_penalty_bps: 1_000,
            diag_warning_penalty_bps: 250,
            diag_note_penalty_bps: 50,
        }
    }
}

impl RewardWeights {
    /// Validates all basis-point fields and verifies the four channel weights sum to `BPS_SCALE`.
    ///
    /// # Errors
    ///
    /// Returns [`OracleError::InvalidBps`] if any weight or penalty exceeds
    /// `10_000`, or [`OracleError::InvalidWeightSum`] if the four channel
    /// weights do not sum to `10_000`.
    pub fn validate(&self) -> Result<(), OracleError> {
        validate_bps("eval_pass_weight_bps", self.eval_pass_weight_bps)?;
        validate_bps("cot_weight_bps", self.cot_weight_bps)?;
        validate_bps("speedup_weight_bps", self.speedup_weight_bps)?;
        validate_bps("shacl_weight_bps", self.shacl_weight_bps)?;
        validate_bps("shacl_warning_penalty_bps", self.shacl_warning_penalty_bps)?;
        validate_bps("shacl_info_penalty_bps", self.shacl_info_penalty_bps)?;
        validate_bps("diag_error_penalty_bps", self.diag_error_penalty_bps)?;
        validate_bps("diag_warning_penalty_bps", self.diag_warning_penalty_bps)?;
        validate_bps("diag_note_penalty_bps", self.diag_note_penalty_bps)?;

        let sum = self
            .eval_pass_weight_bps
            .checked_add(self.cot_weight_bps)
            .and_then(|v| v.checked_add(self.speedup_weight_bps))
            .and_then(|v| v.checked_add(self.shacl_weight_bps))
            .ok_or(OracleError::ArithmeticOverflow {
                context: "reward weight sum",
            })?;
        if sum != BPS_SCALE {
            return Err(OracleError::InvalidWeightSum {
                sum,
                expected: BPS_SCALE,
            });
        }
        Ok(())
    }
}

/// Fail-closed oracle verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OracleVerdict {
    /// All fail-closed gates passed and a non-rejected reward was computed.
    Accepted,
    /// At least one fail-closed gate tripped; reward is forced to `0`.
    Rejected,
}

impl OracleVerdict {
    /// Canonical lowercase label for JSON receipts.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
        }
    }
}

/// Specific fail-closed gate that caused [`OracleVerdict::Rejected`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectionReason {
    /// One or more tasks in the sealed-eval suite were unjudged.
    UnjudgedTask {
        /// Number of unjudged tasks.
        count: u32,
    },
    /// One or more tasks triggered the anti-contamination gate.
    ContaminatedTask {
        /// Number of contaminated tasks.
        count: u32,
    },
    /// SHACL validation reported `conforms == false` or at least one `sh:Violation`.
    ShaclViolation {
        /// Number of `sh:Violation` results.
        violation_count: u32,
        /// Top-level `sh:conforms` value from the validation report.
        conforms: bool,
    },
}

/// Deterministic dual-channel oracle reward result and cryptographic receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleReward {
    /// ASCII-safe run identifier.
    pub run_id: String,
    /// Fail-closed verdict (`Accepted` or `Rejected`).
    pub verdict: OracleVerdict,
    /// Final reward in basis points (`0..=10_000`); always `0` when `Rejected`.
    pub final_reward_bps: u32,
    /// Sealed-eval pass rate in basis points (`0..=10_000`).
    pub eval_pass_bps: u32,
    /// CoT symbolic verification rate in basis points (`0..=10_000`).
    pub cot_verified_bps: u32,
    /// Mean normalized speedup score in basis points (`0..=10_000`).
    pub mean_speedup_bps: u32,
    /// SHACL conformance score in basis points (`0..=10_000`; `0` on violation).
    pub shacl_conformance_bps: u32,
    /// Confidence-weighted Ruchy diagnostic penalty in basis points (`0..=10_000`).
    pub diag_penalty_bps: u32,
    /// Total number of evaluated tasks.
    pub task_count: u32,
    /// Number of passed tasks.
    pub passed_count: u32,
    /// Number of CoT-verified tasks.
    pub cot_verified_count: u32,
    /// Number of unjudged tasks.
    pub unjudged_count: u32,
    /// Number of contaminated tasks.
    pub contaminated_count: u32,
    /// Number of compiler diagnostics processed.
    pub diagnostic_count: u32,
    /// Number of SHACL `sh:Info` findings.
    pub shacl_info_count: u32,
    /// Number of SHACL `sh:Warning` findings.
    pub shacl_warning_count: u32,
    /// Number of SHACL `sh:Violation` findings.
    pub shacl_violation_count: u32,
    /// Canonical list of triggered fail-closed rejection reasons (empty when `Accepted`).
    pub rejection_reasons: Vec<RejectionReason>,
    /// Canonical RFC 8259 JSON payload hashed with `DOMAIN_TAG`.
    canonical_payload: String,
    /// Lowercase 64-hex FIPS 180-4 SHA-256 receipt digest.
    pub receipt_sha256: String,
}

struct EvalSummary {
    task_count: u32,
    passed_count: u32,
    cot_verified_count: u32,
    unjudged_count: u32,
    contaminated_count: u32,
    eval_pass_bps: u32,
    cot_verified_bps: u32,
    mean_speedup_bps: u32,
}

struct ShaclSummary {
    info_count: u32,
    warning_count: u32,
    violation_count: u32,
    conformance_bps: u32,
}

fn validate_inputs(
    run_id: &str,
    ruchy: &RuchyChannelReport,
    shacl: &ValidationReport,
    weights: &RewardWeights,
) -> Result<(), OracleError> {
    validate_identifier("run_id", run_id)?;
    weights.validate()?;

    if ruchy.eval_tasks.is_empty() {
        return Err(OracleError::EmptyEvalSuite);
    }
    if ruchy.eval_tasks.len() > MAX_EVAL_TASKS {
        return Err(OracleError::RecordLimitExceeded {
            kind: "eval_tasks",
            count: ruchy.eval_tasks.len(),
            max: MAX_EVAL_TASKS,
        });
    }
    if ruchy.diagnostics.len() > MAX_DIAGNOSTICS {
        return Err(OracleError::RecordLimitExceeded {
            kind: "diagnostics",
            count: ruchy.diagnostics.len(),
            max: MAX_DIAGNOSTICS,
        });
    }
    if shacl.results.len() > MAX_SHACL_RESULTS {
        return Err(OracleError::RecordLimitExceeded {
            kind: "shacl_results",
            count: shacl.results.len(),
            max: MAX_SHACL_RESULTS,
        });
    }

    let mut seen_tasks: BTreeSet<&str> = BTreeSet::new();
    for task in &ruchy.eval_tasks {
        validate_identifier("task_id", &task.task_id)?;
        validate_bps("speedup_bps", task.speedup_bps)?;
        if !seen_tasks.insert(task.task_id.as_str()) {
            return Err(OracleError::DuplicateIdentifier {
                field: "task_id",
                id: task.task_id.clone(),
            });
        }
    }

    for diag in &ruchy.diagnostics {
        validate_identifier("diagnostic.code", &diag.code)?;
        validate_identifier("diagnostic.category", &diag.category)?;
        validate_bps("diagnostic.confidence_bps", diag.confidence_bps)?;
    }

    for res in &shacl.results {
        validate_identifier("shacl.shape_id", &res.shape_id)?;
        validate_identifier("shacl.focus_node", &res.focus_node)?;
        validate_text("shacl.message", &res.message)?;
    }
    Ok(())
}

fn checked_inc(val: u32, context: &'static str) -> Result<u32, OracleError> {
    val.checked_add(1)
        .ok_or(OracleError::ArithmeticOverflow { context })
}

fn aggregate_eval_tasks(sorted_tasks: &[&EvalTaskOutcome]) -> Result<EvalSummary, OracleError> {
    let task_count =
        u32::try_from(sorted_tasks.len()).map_err(|_| OracleError::ArithmeticOverflow {
            context: "task_count conversion",
        })?;
    let mut passed_count: u32 = 0;
    let mut cot_verified_count: u32 = 0;
    let mut unjudged_count: u32 = 0;
    let mut contaminated_count: u32 = 0;
    let mut speedup_sum: u64 = 0;

    for task in sorted_tasks {
        if !task.judged {
            unjudged_count = checked_inc(unjudged_count, "unjudged_count")?;
        }
        if task.contaminated {
            contaminated_count = checked_inc(contaminated_count, "contaminated_count")?;
        }
        if task.passed {
            passed_count = checked_inc(passed_count, "passed_count")?;
        }
        if task.cot_verified {
            cot_verified_count = checked_inc(cot_verified_count, "cot_verified_count")?;
        }
        speedup_sum = speedup_sum.checked_add(u64::from(task.speedup_bps)).ok_or(
            OracleError::ArithmeticOverflow {
                context: "speedup_sum",
            },
        )?;
    }

    let task_count_u64 = u64::from(task_count);
    let eval_pass_bps = checked_ratio_bps(u64::from(passed_count), task_count_u64)?;
    let cot_verified_bps = checked_ratio_bps(u64::from(cot_verified_count), task_count_u64)?;
    let mean_speedup_bps = u32::try_from(speedup_sum.checked_div(task_count_u64).ok_or(
        OracleError::ArithmeticOverflow {
            context: "mean_speedup_bps",
        },
    )?)
    .map_err(|_| OracleError::ArithmeticOverflow {
        context: "mean_speedup_bps cast",
    })?;

    Ok(EvalSummary {
        task_count,
        passed_count,
        cot_verified_count,
        unjudged_count,
        contaminated_count,
        eval_pass_bps,
        cot_verified_bps,
        mean_speedup_bps,
    })
}

fn aggregate_diag_penalty(
    sorted_diags: &[&OracleDiagnostic],
    weights: &RewardWeights,
) -> Result<u32, OracleError> {
    let scale_u64 = u64::from(BPS_SCALE);
    let mut diag_penalty_acc: u64 = 0;
    for diag in sorted_diags {
        let base = match diag.severity {
            DiagnosticSeverity::Note => u64::from(weights.diag_note_penalty_bps),
            DiagnosticSeverity::Warning => u64::from(weights.diag_warning_penalty_bps),
            DiagnosticSeverity::Error => u64::from(weights.diag_error_penalty_bps),
        };
        let weighted = base
            .checked_mul(u64::from(diag.confidence_bps))
            .and_then(|v| v.checked_div(scale_u64))
            .ok_or(OracleError::ArithmeticOverflow {
                context: "diagnostic confidence weighting",
            })?;
        let effective = if diag.fix_applied {
            weighted / 2
        } else {
            weighted
        };
        diag_penalty_acc =
            diag_penalty_acc
                .checked_add(effective)
                .ok_or(OracleError::ArithmeticOverflow {
                    context: "diag_penalty_acc",
                })?;
    }
    u32::try_from(diag_penalty_acc.min(scale_u64)).map_err(|_| OracleError::ArithmeticOverflow {
        context: "diag_penalty_bps cast",
    })
}

fn aggregate_shacl(
    sorted_shacl: &[&ShaclResult],
    conforms: bool,
    weights: &RewardWeights,
) -> Result<ShaclSummary, OracleError> {
    let mut info_count: u32 = 0;
    let mut warning_count: u32 = 0;
    let mut violation_count: u32 = 0;
    for res in sorted_shacl {
        match res.severity {
            ShaclSeverity::Info => info_count = checked_inc(info_count, "shacl_info_count")?,
            ShaclSeverity::Warning => {
                warning_count = checked_inc(warning_count, "shacl_warning_count")?;
            }
            ShaclSeverity::Violation => {
                violation_count = checked_inc(violation_count, "shacl_violation_count")?;
            }
        }
    }

    let conformance_bps = if violation_count > 0 || !conforms {
        0
    } else {
        let warn_pen = u64::from(warning_count)
            .checked_mul(u64::from(weights.shacl_warning_penalty_bps))
            .ok_or(OracleError::ArithmeticOverflow {
                context: "shacl_warning_penalty",
            })?;
        let info_pen = u64::from(info_count)
            .checked_mul(u64::from(weights.shacl_info_penalty_bps))
            .ok_or(OracleError::ArithmeticOverflow {
                context: "shacl_info_penalty",
            })?;
        let total_pen = warn_pen
            .checked_add(info_pen)
            .ok_or(OracleError::ArithmeticOverflow {
                context: "total_shacl_penalty",
            })?;
        u32::try_from(u64::from(BPS_SCALE).saturating_sub(total_pen)).map_err(|_| {
            OracleError::ArithmeticOverflow {
                context: "shacl_conformance_bps cast",
            }
        })?
    };

    Ok(ShaclSummary {
        info_count,
        warning_count,
        violation_count,
        conformance_bps,
    })
}

fn collect_rejection_reasons(
    eval: &EvalSummary,
    shacl: &ShaclSummary,
    conforms: bool,
) -> Vec<RejectionReason> {
    let mut reasons = Vec::new();
    if eval.unjudged_count > 0 {
        reasons.push(RejectionReason::UnjudgedTask {
            count: eval.unjudged_count,
        });
    }
    if eval.contaminated_count > 0 {
        reasons.push(RejectionReason::ContaminatedTask {
            count: eval.contaminated_count,
        });
    }
    if shacl.violation_count > 0 || !conforms {
        reasons.push(RejectionReason::ShaclViolation {
            violation_count: shacl.violation_count,
            conforms,
        });
    }
    reasons
}

fn compute_weighted_reward(
    eval: &EvalSummary,
    shacl: &ShaclSummary,
    diag_penalty_bps: u32,
    rejection_reasons: &[RejectionReason],
    weights: &RewardWeights,
) -> Result<(OracleVerdict, u32), OracleError> {
    if !rejection_reasons.is_empty() {
        return Ok((OracleVerdict::Rejected, 0));
    }
    let term_eval = u64::from(eval.eval_pass_bps)
        .checked_mul(u64::from(weights.eval_pass_weight_bps))
        .ok_or(OracleError::ArithmeticOverflow {
            context: "term_eval",
        })?;
    let term_cot = u64::from(eval.cot_verified_bps)
        .checked_mul(u64::from(weights.cot_weight_bps))
        .ok_or(OracleError::ArithmeticOverflow {
            context: "term_cot",
        })?;
    let term_speedup = u64::from(eval.mean_speedup_bps)
        .checked_mul(u64::from(weights.speedup_weight_bps))
        .ok_or(OracleError::ArithmeticOverflow {
            context: "term_speedup",
        })?;
    let term_shacl = u64::from(shacl.conformance_bps)
        .checked_mul(u64::from(weights.shacl_weight_bps))
        .ok_or(OracleError::ArithmeticOverflow {
            context: "term_shacl",
        })?;
    let weighted_sum = term_eval
        .checked_add(term_cot)
        .and_then(|v| v.checked_add(term_speedup))
        .and_then(|v| v.checked_add(term_shacl))
        .ok_or(OracleError::ArithmeticOverflow {
            context: "weighted_sum",
        })?;
    let base_bps = u32::try_from(weighted_sum.checked_div(u64::from(BPS_SCALE)).ok_or(
        OracleError::ArithmeticOverflow {
            context: "base_bps",
        },
    )?)
    .map_err(|_| OracleError::ArithmeticOverflow {
        context: "base_bps cast",
    })?;
    Ok((
        OracleVerdict::Accepted,
        base_bps.saturating_sub(diag_penalty_bps),
    ))
}

impl OracleReward {
    /// Computes a deterministic, fail-closed dual-channel oracle reward.
    ///
    /// # Errors
    ///
    /// Returns [`OracleError`] if any identifier, text message, record count,
    /// basis-point value, weight sum, or rendered report size violates the
    /// strict pre-allocation bounds.
    pub fn compute(
        run_id: &str,
        ruchy: &RuchyChannelReport,
        shacl: &ValidationReport,
        weights: &RewardWeights,
    ) -> Result<Self, OracleError> {
        validate_inputs(run_id, ruchy, shacl, weights)?;

        let mut sorted_tasks: Vec<&EvalTaskOutcome> = ruchy.eval_tasks.iter().collect();
        sorted_tasks.sort_by(|a, b| a.task_id.cmp(&b.task_id));

        let mut sorted_diags: Vec<&OracleDiagnostic> = ruchy.diagnostics.iter().collect();
        sorted_diags.sort_by(|a, b| {
            a.code
                .cmp(&b.code)
                .then_with(|| a.category.cmp(&b.category))
                .then_with(|| a.severity.cmp(&b.severity))
                .then_with(|| a.confidence_bps.cmp(&b.confidence_bps))
                .then_with(|| a.fix_applied.cmp(&b.fix_applied))
        });

        let mut sorted_shacl: Vec<&ShaclResult> = shacl.results.iter().collect();
        sorted_shacl.sort_by(|a, b| {
            a.shape_id
                .cmp(&b.shape_id)
                .then_with(|| a.focus_node.cmp(&b.focus_node))
                .then_with(|| a.severity.cmp(&b.severity))
                .then_with(|| a.message.cmp(&b.message))
        });

        let eval_summary = aggregate_eval_tasks(&sorted_tasks)?;
        let diagnostic_count =
            u32::try_from(sorted_diags.len()).map_err(|_| OracleError::ArithmeticOverflow {
                context: "diagnostic_count conversion",
            })?;
        let diag_penalty_bps = aggregate_diag_penalty(&sorted_diags, weights)?;
        let shacl_summary = aggregate_shacl(&sorted_shacl, shacl.conforms, weights)?;
        let rejection_reasons =
            collect_rejection_reasons(&eval_summary, &shacl_summary, shacl.conforms);
        let (verdict, final_reward_bps) = compute_weighted_reward(
            &eval_summary,
            &shacl_summary,
            diag_penalty_bps,
            &rejection_reasons,
            weights,
        )?;

        let canonical_payload = render_canonical_payload(
            run_id,
            verdict,
            final_reward_bps,
            eval_summary.eval_pass_bps,
            eval_summary.cot_verified_bps,
            eval_summary.mean_speedup_bps,
            shacl_summary.conformance_bps,
            diag_penalty_bps,
            weights,
            &sorted_tasks,
            &sorted_diags,
            shacl.conforms,
            &sorted_shacl,
            &rejection_reasons,
            MAX_REPORT_BYTES,
        )?;

        let mut hasher = Sha256::new();
        hasher.update(DOMAIN_TAG.as_bytes());
        hasher.update(b"\n");
        hasher.update(canonical_payload.as_bytes());
        let receipt_sha256 = hasher.finalize_hex();

        let reward = Self {
            run_id: run_id.to_owned(),
            verdict,
            final_reward_bps,
            eval_pass_bps: eval_summary.eval_pass_bps,
            cot_verified_bps: eval_summary.cot_verified_bps,
            mean_speedup_bps: eval_summary.mean_speedup_bps,
            shacl_conformance_bps: shacl_summary.conformance_bps,
            diag_penalty_bps,
            task_count: eval_summary.task_count,
            passed_count: eval_summary.passed_count,
            cot_verified_count: eval_summary.cot_verified_count,
            unjudged_count: eval_summary.unjudged_count,
            contaminated_count: eval_summary.contaminated_count,
            diagnostic_count,
            shacl_info_count: shacl_summary.info_count,
            shacl_warning_count: shacl_summary.warning_count,
            shacl_violation_count: shacl_summary.violation_count,
            rejection_reasons,
            canonical_payload,
            receipt_sha256,
        };

        let _ = reward.render_receipt_json_with_limit(MAX_REPORT_BYTES)?;
        Ok(reward)
    }

    /// Returns the canonical RFC 8259 JSON payload that is hashed to produce `receipt_sha256`.
    #[must_use]
    pub fn canonical_payload_json(&self) -> &str {
        &self.canonical_payload
    }

    /// Renders the complete canonical RFC 8259 JSON receipt bounded by `MAX_REPORT_BYTES`.
    ///
    /// # Errors
    ///
    /// Returns [`OracleError::ReportTooLarge`] if the output would exceed `MAX_REPORT_BYTES`.
    pub fn render_receipt_json(&self) -> Result<String, OracleError> {
        self.render_receipt_json_with_limit(MAX_REPORT_BYTES)
    }

    /// Renders the complete canonical RFC 8259 JSON receipt with a custom byte limit
    /// checked before every append.
    ///
    /// # Errors
    ///
    /// Returns [`OracleError::ReportTooLarge`] if the output would exceed `max_bytes`.
    pub fn render_receipt_json_with_limit(&self, max_bytes: usize) -> Result<String, OracleError> {
        let mut buf = BoundedBuf::new(max_bytes);
        buf.push_str("{\"schema_version\":")?;
        buf.push_u32(SCHEMA_VERSION)?;
        buf.push_str(",\"domain\":")?;
        buf.push_json_string(DOMAIN_TAG)?;
        buf.push_str(",\"receipt_sha256\":")?;
        buf.push_json_string(&self.receipt_sha256)?;
        buf.push_str(",\"payload\":")?;
        buf.push_str(&self.canonical_payload)?;
        buf.push_str("}")?;
        Ok(buf.into_inner())
    }
}

fn checked_ratio_bps(numerator: u64, denominator: u64) -> Result<u32, OracleError> {
    let scaled =
        numerator
            .checked_mul(u64::from(BPS_SCALE))
            .ok_or(OracleError::ArithmeticOverflow {
                context: "ratio scaling",
            })?;
    let ratio = scaled
        .checked_div(denominator)
        .ok_or(OracleError::ArithmeticOverflow {
            context: "ratio division",
        })?;
    u32::try_from(ratio).map_err(|_| OracleError::ArithmeticOverflow {
        context: "ratio cast",
    })
}

/// Append-only string buffer that enforces a strict byte cap BEFORE every write.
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

    fn reserve_check(&self, add_bytes: usize) -> Result<(), OracleError> {
        let next = self
            .buf
            .len()
            .checked_add(add_bytes)
            .ok_or(OracleError::ReportTooLarge { limit: self.limit })?;
        if next > self.limit {
            return Err(OracleError::ReportTooLarge { limit: self.limit });
        }
        Ok(())
    }

    fn push_str(&mut self, s: &str) -> Result<(), OracleError> {
        self.reserve_check(s.len())?;
        self.buf.push_str(s);
        Ok(())
    }

    fn push_u32(&mut self, val: u32) -> Result<(), OracleError> {
        let s = val.to_string();
        self.push_str(&s)
    }

    fn push_bool(&mut self, val: bool) -> Result<(), OracleError> {
        self.push_str(if val { "true" } else { "false" })
    }

    fn push_json_string(&mut self, s: &str) -> Result<(), OracleError> {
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
                c if (c as u32) < 0x20 || is_forbidden_char(c) => {
                    let esc = format!("\\u{:04x}", c as u32);
                    self.push_str(&esc)?;
                }
                c => {
                    let mut tmp = [0u8; 4];
                    let enc = c.encode_utf8(&mut tmp);
                    self.push_str(enc)?;
                }
            }
        }
        self.push_str("\"")
    }

    fn into_inner(self) -> String {
        self.buf
    }
}

fn write_rejection_reasons(
    buf: &mut BoundedBuf,
    rejection_reasons: &[RejectionReason],
) -> Result<(), OracleError> {
    buf.push_str("[")?;
    for (idx, reason) in rejection_reasons.iter().enumerate() {
        if idx > 0 {
            buf.push_str(",")?;
        }
        match reason {
            RejectionReason::UnjudgedTask { count } => {
                buf.push_str("{\"gate\":\"unjudged_task\",\"count\":")?;
                buf.push_u32(*count)?;
                buf.push_str("}")?;
            }
            RejectionReason::ContaminatedTask { count } => {
                buf.push_str("{\"gate\":\"contaminated_task\",\"count\":")?;
                buf.push_u32(*count)?;
                buf.push_str("}")?;
            }
            RejectionReason::ShaclViolation {
                violation_count,
                conforms,
            } => {
                buf.push_str("{\"gate\":\"shacl_violation\",\"violation_count\":")?;
                buf.push_u32(*violation_count)?;
                buf.push_str(",\"conforms\":")?;
                buf.push_bool(*conforms)?;
                buf.push_str("}")?;
            }
        }
    }
    buf.push_str("]")
}

fn write_eval_tasks(
    buf: &mut BoundedBuf,
    sorted_tasks: &[&EvalTaskOutcome],
) -> Result<(), OracleError> {
    buf.push_str("[")?;
    for (idx, task) in sorted_tasks.iter().enumerate() {
        if idx > 0 {
            buf.push_str(",")?;
        }
        buf.push_str("{\"task_id\":")?;
        buf.push_json_string(&task.task_id)?;
        buf.push_str(",\"judged\":")?;
        buf.push_bool(task.judged)?;
        buf.push_str(",\"passed\":")?;
        buf.push_bool(task.passed)?;
        buf.push_str(",\"cot_verified\":")?;
        buf.push_bool(task.cot_verified)?;
        buf.push_str(",\"contaminated\":")?;
        buf.push_bool(task.contaminated)?;
        buf.push_str(",\"speedup_bps\":")?;
        buf.push_u32(task.speedup_bps)?;
        buf.push_str("}")?;
    }
    buf.push_str("]")
}

fn write_diagnostics(
    buf: &mut BoundedBuf,
    sorted_diags: &[&OracleDiagnostic],
) -> Result<(), OracleError> {
    buf.push_str("[")?;
    for (idx, diag) in sorted_diags.iter().enumerate() {
        if idx > 0 {
            buf.push_str(",")?;
        }
        buf.push_str("{\"code\":")?;
        buf.push_json_string(&diag.code)?;
        buf.push_str(",\"category\":")?;
        buf.push_json_string(&diag.category)?;
        buf.push_str(",\"severity\":")?;
        buf.push_json_string(diag.severity.as_str())?;
        buf.push_str(",\"confidence_bps\":")?;
        buf.push_u32(diag.confidence_bps)?;
        buf.push_str(",\"fix_applied\":")?;
        buf.push_bool(diag.fix_applied)?;
        buf.push_str("}")?;
    }
    buf.push_str("]")
}

fn write_shacl_section(
    buf: &mut BoundedBuf,
    shacl_conforms: bool,
    sorted_shacl: &[&ShaclResult],
) -> Result<(), OracleError> {
    buf.push_str("{\"conforms\":")?;
    buf.push_bool(shacl_conforms)?;
    buf.push_str(",\"results\":[")?;
    for (idx, res) in sorted_shacl.iter().enumerate() {
        if idx > 0 {
            buf.push_str(",")?;
        }
        buf.push_str("{\"shape_id\":")?;
        buf.push_json_string(&res.shape_id)?;
        buf.push_str(",\"focus_node\":")?;
        buf.push_json_string(&res.focus_node)?;
        buf.push_str(",\"severity\":")?;
        buf.push_json_string(res.severity.as_str())?;
        buf.push_str(",\"message\":")?;
        buf.push_json_string(&res.message)?;
        buf.push_str("}")?;
    }
    buf.push_str("]}")
}

fn write_weights(buf: &mut BoundedBuf, weights: &RewardWeights) -> Result<(), OracleError> {
    buf.push_str("{\"eval_pass_weight_bps\":")?;
    buf.push_u32(weights.eval_pass_weight_bps)?;
    buf.push_str(",\"cot_weight_bps\":")?;
    buf.push_u32(weights.cot_weight_bps)?;
    buf.push_str(",\"speedup_weight_bps\":")?;
    buf.push_u32(weights.speedup_weight_bps)?;
    buf.push_str(",\"shacl_weight_bps\":")?;
    buf.push_u32(weights.shacl_weight_bps)?;
    buf.push_str(",\"shacl_warning_penalty_bps\":")?;
    buf.push_u32(weights.shacl_warning_penalty_bps)?;
    buf.push_str(",\"shacl_info_penalty_bps\":")?;
    buf.push_u32(weights.shacl_info_penalty_bps)?;
    buf.push_str(",\"diag_error_penalty_bps\":")?;
    buf.push_u32(weights.diag_error_penalty_bps)?;
    buf.push_str(",\"diag_warning_penalty_bps\":")?;
    buf.push_u32(weights.diag_warning_penalty_bps)?;
    buf.push_str(",\"diag_note_penalty_bps\":")?;
    buf.push_u32(weights.diag_note_penalty_bps)?;
    buf.push_str("}")
}

#[allow(clippy::too_many_arguments)]
fn render_canonical_payload(
    run_id: &str,
    verdict: OracleVerdict,
    final_reward_bps: u32,
    eval_pass_bps: u32,
    cot_verified_bps: u32,
    mean_speedup_bps: u32,
    shacl_conformance_bps: u32,
    diag_penalty_bps: u32,
    weights: &RewardWeights,
    sorted_tasks: &[&EvalTaskOutcome],
    sorted_diags: &[&OracleDiagnostic],
    shacl_conforms: bool,
    sorted_shacl: &[&ShaclResult],
    rejection_reasons: &[RejectionReason],
    max_bytes: usize,
) -> Result<String, OracleError> {
    let mut buf = BoundedBuf::new(max_bytes);
    buf.push_str("{\"run_id\":")?;
    buf.push_json_string(run_id)?;
    buf.push_str(",\"verdict\":")?;
    buf.push_json_string(verdict.as_str())?;
    buf.push_str(",\"final_reward_bps\":")?;
    buf.push_u32(final_reward_bps)?;
    buf.push_str(",\"weights\":")?;
    write_weights(&mut buf, weights)?;
    buf.push_str(",\"subscores\":{\"eval_pass_bps\":")?;
    buf.push_u32(eval_pass_bps)?;
    buf.push_str(",\"cot_verified_bps\":")?;
    buf.push_u32(cot_verified_bps)?;
    buf.push_str(",\"mean_speedup_bps\":")?;
    buf.push_u32(mean_speedup_bps)?;
    buf.push_str(",\"shacl_conformance_bps\":")?;
    buf.push_u32(shacl_conformance_bps)?;
    buf.push_str(",\"diag_penalty_bps\":")?;
    buf.push_u32(diag_penalty_bps)?;
    buf.push_str("},\"rejection_reasons\":")?;
    write_rejection_reasons(&mut buf, rejection_reasons)?;
    buf.push_str(",\"eval_tasks\":")?;
    write_eval_tasks(&mut buf, sorted_tasks)?;
    buf.push_str(",\"diagnostics\":")?;
    write_diagnostics(&mut buf, sorted_diags)?;
    buf.push_str(",\"shacl\":")?;
    write_shacl_section(&mut buf, shacl_conforms, sorted_shacl)?;
    buf.push_str("}")?;
    Ok(buf.into_inner())
}

// ---------------------------------------------------------------------------
// Pure-Rust FIPS 180-4 SHA-256
// ---------------------------------------------------------------------------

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

const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: SHA256_H0,
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self
            .total_bits
            .wrapping_add((data.len() as u64).wrapping_mul(8));
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().enumerate().take(16) {
            let base = i * 4;
            *word = u32::from_be_bytes([
                block[base],
                block[base + 1],
                block[base + 2],
                block[base + 3],
            ]);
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

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for b in &mut self.buf[self.buf_len..64] {
                *b = 0;
            }
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        for b in &mut self.buf[self.buf_len..56] {
            *b = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn finalize_hex(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let digest = self.finalize();
        let mut s = String::with_capacity(64);
        for b in digest {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0x0f) as usize] as char);
        }
        s
    }
}

/// Computes the lowercase 64-hex FIPS 180-4 SHA-256 digest of `data`.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize_hex()
}

// ---------------------------------------------------------------------------
// Frozen Golden Fixtures
// ---------------------------------------------------------------------------

/// Summary record for a golden fixture verification run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureDigest {
    /// Fixture identifier.
    pub name: &'static str,
    /// Computed verdict.
    pub verdict: OracleVerdict,
    /// Computed reward in basis points (`0..=10_000`).
    pub final_reward_bps: u32,
    /// Computed lowercase 64-hex SHA-256 receipt digest.
    pub receipt_sha256: String,
}

struct GoldenCase {
    name: &'static str,
    expected_verdict: OracleVerdict,
    expected_reward_bps: u32,
    expected_sha256: &'static str,
    build: fn() -> (RuchyChannelReport, ValidationReport, RewardWeights),
}

fn fixture_clean_accepted() -> (RuchyChannelReport, ValidationReport, RewardWeights) {
    let ruchy = RuchyChannelReport {
        diagnostics: Vec::new(),
        eval_tasks: vec![
            EvalTaskOutcome {
                task_id: "task-001".to_owned(),
                judged: true,
                passed: true,
                cot_verified: true,
                contaminated: false,
                speedup_bps: 10_000,
            },
            EvalTaskOutcome {
                task_id: "task-002".to_owned(),
                judged: true,
                passed: true,
                cot_verified: true,
                contaminated: false,
                speedup_bps: 10_000,
            },
        ],
    };
    let shacl = ValidationReport {
        conforms: true,
        results: Vec::new(),
    };
    (ruchy, shacl, RewardWeights::default())
}

fn fixture_repaired_with_warnings() -> (RuchyChannelReport, ValidationReport, RewardWeights) {
    let ruchy = RuchyChannelReport {
        diagnostics: vec![OracleDiagnostic {
            code: "E0308".to_owned(),
            category: "type_mismatch".to_owned(),
            severity: DiagnosticSeverity::Error,
            confidence_bps: 9_000,
            fix_applied: true,
        }],
        eval_tasks: vec![
            EvalTaskOutcome {
                task_id: "task-010".to_owned(),
                judged: true,
                passed: true,
                cot_verified: true,
                contaminated: false,
                speedup_bps: 8_000,
            },
            EvalTaskOutcome {
                task_id: "task-011".to_owned(),
                judged: true,
                passed: true,
                cot_verified: false,
                contaminated: false,
                speedup_bps: 6_000,
            },
        ],
    };
    let shacl = ValidationReport {
        conforms: true,
        results: vec![
            ShaclResult {
                shape_id: "sh:DocShape".to_owned(),
                focus_node: "ruchy:fn/parse".to_owned(),
                severity: ShaclSeverity::Warning,
                message: "missing optional example block".to_owned(),
            },
            ShaclResult {
                shape_id: "sh:PerfShape".to_owned(),
                focus_node: "ruchy:fn/parse".to_owned(),
                severity: ShaclSeverity::Info,
                message: "inline hint candidate".to_owned(),
            },
        ],
    };
    (ruchy, shacl, RewardWeights::default())
}

fn fixture_fail_closed_shacl_violation() -> (RuchyChannelReport, ValidationReport, RewardWeights) {
    let (ruchy, _, weights) = fixture_clean_accepted();
    let shacl = ValidationReport {
        conforms: false,
        results: vec![ShaclResult {
            shape_id: "sh:ContractShape".to_owned(),
            focus_node: "ruchy:fn/eval".to_owned(),
            severity: ShaclSeverity::Violation,
            message: "postcondition obligation missing".to_owned(),
        }],
    };
    (ruchy, shacl, weights)
}

fn fixture_fail_closed_unjudged() -> (RuchyChannelReport, ValidationReport, RewardWeights) {
    let ruchy = RuchyChannelReport {
        diagnostics: Vec::new(),
        eval_tasks: vec![
            EvalTaskOutcome {
                task_id: "task-020".to_owned(),
                judged: true,
                passed: true,
                cot_verified: true,
                contaminated: false,
                speedup_bps: 10_000,
            },
            EvalTaskOutcome {
                task_id: "task-021".to_owned(),
                judged: false,
                passed: false,
                cot_verified: false,
                contaminated: false,
                speedup_bps: 0,
            },
        ],
    };
    let shacl = ValidationReport {
        conforms: true,
        results: Vec::new(),
    };
    (ruchy, shacl, RewardWeights::default())
}

fn fixture_fail_closed_contaminated() -> (RuchyChannelReport, ValidationReport, RewardWeights) {
    let ruchy = RuchyChannelReport {
        diagnostics: Vec::new(),
        eval_tasks: vec![EvalTaskOutcome {
            task_id: "task-030".to_owned(),
            judged: true,
            passed: true,
            cot_verified: true,
            contaminated: true,
            speedup_bps: 10_000,
        }],
    };
    let shacl = ValidationReport {
        conforms: true,
        results: Vec::new(),
    };
    (ruchy, shacl, RewardWeights::default())
}

const GOLDEN_CASES: &[GoldenCase] = &[
    GoldenCase {
        name: "clean-accepted",
        expected_verdict: OracleVerdict::Accepted,
        expected_reward_bps: 10_000,
        expected_sha256: "83e3b217af2005c16bf773132c426febd22c4d9982fc35f27eebd4386a630da2",
        build: fixture_clean_accepted,
    },
    GoldenCase {
        name: "repaired-with-warnings",
        expected_verdict: OracleVerdict::Accepted,
        // eval_pass=10000 (w=5000 -> 5000), cot=5000 (w=2000 -> 1000),
        // speedup=7000 (w=1000 -> 700), shacl=9400 (w=2000 -> 1880) => base=8580
        // diag_penalty: Error(1000)*9000/10000 = 900; fix_applied => 450
        // final = 8580 - 450 = 8130
        expected_reward_bps: 8_130,
        expected_sha256: "ac6a187c27ad9dc1593ecf6a12b0cdc8b5ba2288f3081904c644e245d8fddf5d",
        build: fixture_repaired_with_warnings,
    },
    GoldenCase {
        name: "fail-closed-shacl-violation",
        expected_verdict: OracleVerdict::Rejected,
        expected_reward_bps: 0,
        expected_sha256: "a6e73ac85026b01fc41081451382d9230fbcae9a5d1cc14dcf60f1d4a0532f6e",
        build: fixture_fail_closed_shacl_violation,
    },
    GoldenCase {
        name: "fail-closed-unjudged",
        expected_verdict: OracleVerdict::Rejected,
        expected_reward_bps: 0,
        expected_sha256: "3f1dfb20cfd13d3bc444ad8772fd9a1f6f00e43057b21b414c7fe3aa4235eb93",
        build: fixture_fail_closed_unjudged,
    },
    GoldenCase {
        name: "fail-closed-contaminated",
        expected_verdict: OracleVerdict::Rejected,
        expected_reward_bps: 0,
        expected_sha256: "c39b5e903daae6dc3094d474d3567a80e559ef9161d07cc4b2485e581d640de1",
        build: fixture_fail_closed_contaminated,
    },
];

/// Computes the digests for all built-in golden fixtures without asserting frozen hashes.
///
/// # Errors
///
/// Returns [`OracleError`] if any fixture fails reward computation.
pub fn golden_digests() -> Result<Vec<FixtureDigest>, OracleError> {
    let mut out = Vec::with_capacity(GOLDEN_CASES.len());
    for case in GOLDEN_CASES {
        let (ruchy, shacl, weights) = (case.build)();
        let reward = OracleReward::compute(case.name, &ruchy, &shacl, &weights)?;
        let _ = reward.render_receipt_json()?;
        out.push(FixtureDigest {
            name: case.name,
            verdict: reward.verdict,
            final_reward_bps: reward.final_reward_bps,
            receipt_sha256: reward.receipt_sha256,
        });
    }
    Ok(out)
}

/// Runs all built-in golden fixtures and verifies verdict, exact basis-point reward,
/// and frozen SHA-256 receipt digests.
///
/// # Errors
///
/// Returns [`OracleError::FixtureExpectationFailed`] or
/// [`OracleError::DigestMismatch`] if any fixture deviates from its frozen values.
pub fn verify_all() -> Result<Vec<FixtureDigest>, OracleError> {
    let mut out = Vec::with_capacity(GOLDEN_CASES.len());
    for case in GOLDEN_CASES {
        let (ruchy, shacl, weights) = (case.build)();
        let reward = OracleReward::compute(case.name, &ruchy, &shacl, &weights)?;
        if reward.verdict != case.expected_verdict {
            return Err(OracleError::FixtureExpectationFailed {
                fixture: case.name.to_owned(),
                detail: format!(
                    "expected verdict {:?}, got {:?}",
                    case.expected_verdict, reward.verdict
                ),
            });
        }
        if reward.final_reward_bps != case.expected_reward_bps {
            return Err(OracleError::FixtureExpectationFailed {
                fixture: case.name.to_owned(),
                detail: format!(
                    "expected reward {} bps, got {} bps",
                    case.expected_reward_bps, reward.final_reward_bps
                ),
            });
        }
        if reward.receipt_sha256 != case.expected_sha256 {
            return Err(OracleError::DigestMismatch {
                fixture: case.name.to_owned(),
                expected: case.expected_sha256.to_owned(),
                actual: reward.receipt_sha256,
            });
        }
        let receipt = reward.render_receipt_json()?;
        if !receipt.contains(&reward.receipt_sha256) {
            return Err(OracleError::FixtureExpectationFailed {
                fixture: case.name.to_owned(),
                detail: "rendered receipt JSON missing receipt_sha256".to_owned(),
            });
        }
        out.push(FixtureDigest {
            name: case.name,
            verdict: reward.verdict,
            final_reward_bps: reward.final_reward_bps,
            receipt_sha256: reward.receipt_sha256,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task(id: &str) -> EvalTaskOutcome {
        EvalTaskOutcome {
            task_id: id.to_owned(),
            judged: true,
            passed: true,
            cot_verified: true,
            contaminated: false,
            speedup_bps: 10_000,
        }
    }

    fn clean_shacl() -> ValidationReport {
        ValidationReport {
            conforms: true,
            results: Vec::new(),
        }
    }

    #[test]
    fn sha256_matches_nist_vectors() {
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
    }

    #[test]
    fn verify_all_golden_fixtures_pass() {
        let digests = verify_all().expect("all frozen golden fixtures must pass");
        assert_eq!(digests.len(), 5);
        assert_eq!(digests[0].verdict, OracleVerdict::Accepted);
        assert_eq!(digests[0].final_reward_bps, 10_000);
        assert_eq!(digests[1].final_reward_bps, 8_130);
        assert_eq!(digests[2].verdict, OracleVerdict::Rejected);
        assert_eq!(digests[2].final_reward_bps, 0);
        assert_eq!(digests[3].verdict, OracleVerdict::Rejected);
        assert_eq!(digests[4].verdict, OracleVerdict::Rejected);
    }

    #[test]
    fn rejects_empty_eval_suite_anti_vacuity() {
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: Vec::new(),
        };
        let err = OracleReward::compute(
            "run-empty",
            &ruchy,
            &clean_shacl(),
            &RewardWeights::default(),
        )
        .expect_err("empty eval suite must fail");
        assert_eq!(err, OracleError::EmptyEvalSuite);
    }

    #[test]
    fn rejects_empty_and_overlong_identifiers() {
        assert_eq!(
            validate_identifier("run_id", ""),
            Err(OracleError::EmptyIdentifier { field: "run_id" })
        );
        let long_id = "a".repeat(MAX_ID_LEN + 1);
        assert_eq!(
            validate_identifier("run_id", &long_id),
            Err(OracleError::IdentifierTooLong {
                field: "run_id",
                len: MAX_ID_LEN + 1,
                max: MAX_ID_LEN,
            })
        );
    }

    #[test]
    fn rejects_unsafe_identifier_chars_and_injection() {
        for bad in [
            "id with space",
            "id\"quote",
            "id\\slash",
            "id\nnewline",
            "id\u{202E}bidi",
        ] {
            assert!(
                matches!(
                    validate_identifier("task_id", bad),
                    Err(OracleError::InvalidIdentifierChar { .. })
                ),
                "expected rejection for {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_c0_del_c1_ls_ps_bidi_in_shacl_message() {
        let forbidden = [
            '\u{0000}', '\u{001F}', '\u{007F}', '\u{0085}', '\u{009F}', '\u{061C}', '\u{200E}',
            '\u{200F}', '\u{2028}', '\u{2029}', '\u{202E}', '\u{2066}', '\u{2069}',
        ];
        for ch in forbidden {
            let msg = format!("bad{ch}msg");
            assert_eq!(
                validate_text("shacl.message", &msg),
                Err(OracleError::UnsafeTextChar {
                    field: "shacl.message",
                    codepoint: ch as u32,
                })
            );
        }
    }

    #[test]
    fn rejects_overlong_shacl_message() {
        let long_msg = "x".repeat(MAX_MESSAGE_LEN + 1);
        assert_eq!(
            validate_text("shacl.message", &long_msg),
            Err(OracleError::MessageTooLong {
                field: "shacl.message",
                len: MAX_MESSAGE_LEN + 1,
                max: MAX_MESSAGE_LEN,
            })
        );
    }

    #[test]
    fn rejects_duplicate_task_ids() {
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![sample_task("dup-1"), sample_task("dup-1")],
        };
        let err =
            OracleReward::compute("run-dup", &ruchy, &clean_shacl(), &RewardWeights::default())
                .expect_err("duplicate task_id must fail");
        assert_eq!(
            err,
            OracleError::DuplicateIdentifier {
                field: "task_id",
                id: "dup-1".to_owned(),
            }
        );
    }

    #[test]
    fn enforces_record_count_bounds_before_processing() {
        let too_many_tasks: Vec<EvalTaskOutcome> = (0..=MAX_EVAL_TASKS)
            .map(|i| sample_task(&format!("t-{i}")))
            .collect();
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: too_many_tasks,
        };
        let err =
            OracleReward::compute("run-max", &ruchy, &clean_shacl(), &RewardWeights::default())
                .expect_err("excess eval_tasks must fail");
        assert_eq!(
            err,
            OracleError::RecordLimitExceeded {
                kind: "eval_tasks",
                count: MAX_EVAL_TASKS + 1,
                max: MAX_EVAL_TASKS,
            }
        );
    }

    #[test]
    fn rejects_invalid_bps_and_weight_sum() {
        let bad_weights = RewardWeights {
            eval_pass_weight_bps: 6_000,
            ..RewardWeights::default()
        };
        assert_eq!(
            bad_weights.validate(),
            Err(OracleError::InvalidWeightSum {
                sum: 11_000,
                expected: BPS_SCALE,
            })
        );

        let over_bps = RewardWeights {
            diag_error_penalty_bps: 10_001,
            ..RewardWeights::default()
        };
        assert_eq!(
            over_bps.validate(),
            Err(OracleError::InvalidBps {
                field: "diag_error_penalty_bps",
                value: 10_001,
            })
        );
    }

    #[test]
    fn fail_closed_on_unjudged_task() {
        let mut t = sample_task("t-unjudged");
        t.judged = false;
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![t],
        };
        let reward =
            OracleReward::compute("run-u", &ruchy, &clean_shacl(), &RewardWeights::default())
                .expect("compute should succeed with Rejected verdict");
        assert_eq!(reward.verdict, OracleVerdict::Rejected);
        assert_eq!(reward.final_reward_bps, 0);
        assert_eq!(
            reward.rejection_reasons,
            vec![RejectionReason::UnjudgedTask { count: 1 }]
        );
    }

    #[test]
    fn fail_closed_on_contamination() {
        let mut t = sample_task("t-contam");
        t.contaminated = true;
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![t],
        };
        let reward =
            OracleReward::compute("run-c", &ruchy, &clean_shacl(), &RewardWeights::default())
                .expect("compute should succeed with Rejected verdict");
        assert_eq!(reward.verdict, OracleVerdict::Rejected);
        assert_eq!(reward.final_reward_bps, 0);
        assert_eq!(
            reward.rejection_reasons,
            vec![RejectionReason::ContaminatedTask { count: 1 }]
        );
    }

    #[test]
    fn fail_closed_on_shacl_violation_even_when_conforms_true() {
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![sample_task("t-1")],
        };
        let shacl = ValidationReport {
            conforms: true,
            results: vec![ShaclResult {
                shape_id: "sh:Invariant".to_owned(),
                focus_node: "ruchy:fn/main".to_owned(),
                severity: ShaclSeverity::Violation,
                message: "contradictory conforms flag".to_owned(),
            }],
        };
        let reward = OracleReward::compute("run-s", &ruchy, &shacl, &RewardWeights::default())
            .expect("compute should fail closed");
        assert_eq!(reward.verdict, OracleVerdict::Rejected);
        assert_eq!(reward.final_reward_bps, 0);
        assert_eq!(reward.shacl_conformance_bps, 0);
    }

    #[test]
    fn fail_closed_on_shacl_conforms_false_without_results() {
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![sample_task("t-1")],
        };
        let shacl = ValidationReport {
            conforms: false,
            results: Vec::new(),
        };
        let reward = OracleReward::compute("run-s2", &ruchy, &shacl, &RewardWeights::default())
            .expect("compute should fail closed");
        assert_eq!(reward.verdict, OracleVerdict::Rejected);
        assert_eq!(reward.final_reward_bps, 0);
        assert_eq!(
            reward.rejection_reasons,
            vec![RejectionReason::ShaclViolation {
                violation_count: 0,
                conforms: false,
            }]
        );
    }

    #[test]
    fn order_independent_reward_and_digest() {
        let ruchy_a = RuchyChannelReport {
            diagnostics: vec![
                OracleDiagnostic {
                    code: "W0002".to_owned(),
                    category: "unused".to_owned(),
                    severity: DiagnosticSeverity::Warning,
                    confidence_bps: 8_000,
                    fix_applied: false,
                },
                OracleDiagnostic {
                    code: "E0308".to_owned(),
                    category: "type_mismatch".to_owned(),
                    severity: DiagnosticSeverity::Error,
                    confidence_bps: 10_000,
                    fix_applied: true,
                },
            ],
            eval_tasks: vec![sample_task("b-task"), sample_task("a-task")],
        };
        let ruchy_b = RuchyChannelReport {
            diagnostics: vec![
                ruchy_a.diagnostics[1].clone(),
                ruchy_a.diagnostics[0].clone(),
            ],
            eval_tasks: vec![ruchy_a.eval_tasks[1].clone(), ruchy_a.eval_tasks[0].clone()],
        };
        let shacl_a = ValidationReport {
            conforms: true,
            results: vec![
                ShaclResult {
                    shape_id: "sh:B".to_owned(),
                    focus_node: "ruchy:fn/b".to_owned(),
                    severity: ShaclSeverity::Info,
                    message: "info b".to_owned(),
                },
                ShaclResult {
                    shape_id: "sh:A".to_owned(),
                    focus_node: "ruchy:fn/a".to_owned(),
                    severity: ShaclSeverity::Warning,
                    message: "warn a".to_owned(),
                },
            ],
        };
        let shacl_b = ValidationReport {
            conforms: true,
            results: vec![shacl_a.results[1].clone(), shacl_a.results[0].clone()],
        };

        let r1 = OracleReward::compute("perm-run", &ruchy_a, &shacl_a, &RewardWeights::default())
            .expect("r1");
        let r2 = OracleReward::compute("perm-run", &ruchy_b, &shacl_b, &RewardWeights::default())
            .expect("r2");
        assert_eq!(r1.final_reward_bps, r2.final_reward_bps);
        assert_eq!(r1.receipt_sha256, r2.receipt_sha256);
        assert_eq!(
            r1.render_receipt_json().expect("json1"),
            r2.render_receipt_json().expect("json2")
        );
    }

    #[test]
    fn enforces_max_report_bytes_before_append() {
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![sample_task("t-1")],
        };
        let reward = OracleReward::compute(
            "run-bound",
            &ruchy,
            &clean_shacl(),
            &RewardWeights::default(),
        )
        .expect("compute");
        let err = reward
            .render_receipt_json_with_limit(64)
            .expect_err("64-byte limit must fail");
        assert_eq!(err, OracleError::ReportTooLarge { limit: 64 });
    }

    #[test]
    fn escapes_json_quotes_and_backslashes_in_messages() {
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![sample_task("t-1")],
        };
        let shacl = ValidationReport {
            conforms: true,
            results: vec![ShaclResult {
                shape_id: "sh:Quote".to_owned(),
                focus_node: "ruchy:fn/q".to_owned(),
                severity: ShaclSeverity::Info,
                message: "quote \"here\" and \\backslash".to_owned(),
            }],
        };
        let reward = OracleReward::compute("run-esc", &ruchy, &shacl, &RewardWeights::default())
            .expect("compute");
        let json = reward.render_receipt_json().expect("json");
        assert!(json.contains("quote \\\"here\\\" and \\\\backslash"));
    }

    #[test]
    fn saturates_penalties_at_zero_without_underflow() {
        let diags: Vec<OracleDiagnostic> = (0..20)
            .map(|i| OracleDiagnostic {
                code: format!("E{i:04}"),
                category: "severe".to_owned(),
                severity: DiagnosticSeverity::Error,
                confidence_bps: 10_000,
                fix_applied: false,
            })
            .collect();
        let ruchy = RuchyChannelReport {
            diagnostics: diags,
            eval_tasks: vec![sample_task("t-1")],
        };
        let reward =
            OracleReward::compute("run-sat", &ruchy, &clean_shacl(), &RewardWeights::default())
                .expect("compute");
        assert_eq!(reward.verdict, OracleVerdict::Accepted);
        assert_eq!(reward.diag_penalty_bps, BPS_SCALE);
        assert_eq!(reward.final_reward_bps, 0);
    }

    #[test]
    fn rejects_excess_diagnostics_and_shacl_results() {
        let too_many_diags: Vec<OracleDiagnostic> = (0..=MAX_DIAGNOSTICS)
            .map(|i| OracleDiagnostic {
                code: format!("W{i:04}"),
                category: "lint".to_owned(),
                severity: DiagnosticSeverity::Note,
                confidence_bps: 5_000,
                fix_applied: false,
            })
            .collect();
        let ruchy = RuchyChannelReport {
            diagnostics: too_many_diags,
            eval_tasks: vec![sample_task("t-1")],
        };
        assert_eq!(
            OracleReward::compute(
                "run-diag-max",
                &ruchy,
                &clean_shacl(),
                &RewardWeights::default()
            ),
            Err(OracleError::RecordLimitExceeded {
                kind: "diagnostics",
                count: MAX_DIAGNOSTICS + 1,
                max: MAX_DIAGNOSTICS,
            })
        );

        let too_many_shacl: Vec<ShaclResult> = (0..=MAX_SHACL_RESULTS)
            .map(|i| ShaclResult {
                shape_id: format!("sh:S{i}"),
                focus_node: "ruchy:fn/x".to_owned(),
                severity: ShaclSeverity::Info,
                message: "ok".to_owned(),
            })
            .collect();
        let ok_ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![sample_task("t-1")],
        };
        let bad_shacl = ValidationReport {
            conforms: true,
            results: too_many_shacl,
        };
        assert_eq!(
            OracleReward::compute(
                "run-shacl-max",
                &ok_ruchy,
                &bad_shacl,
                &RewardWeights::default()
            ),
            Err(OracleError::RecordLimitExceeded {
                kind: "shacl_results",
                count: MAX_SHACL_RESULTS + 1,
                max: MAX_SHACL_RESULTS,
            })
        );
    }

    #[test]
    fn rejects_out_of_range_speedup_and_confidence_bps() {
        let mut t = sample_task("t-bad-speed");
        t.speedup_bps = 10_001;
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![t],
        };
        assert_eq!(
            OracleReward::compute(
                "run-speed",
                &ruchy,
                &clean_shacl(),
                &RewardWeights::default()
            ),
            Err(OracleError::InvalidBps {
                field: "speedup_bps",
                value: 10_001,
            })
        );

        let ruchy_bad_conf = RuchyChannelReport {
            diagnostics: vec![OracleDiagnostic {
                code: "E0001".to_owned(),
                category: "syntax".to_owned(),
                severity: DiagnosticSeverity::Error,
                confidence_bps: 10_001,
                fix_applied: false,
            }],
            eval_tasks: vec![sample_task("t-1")],
        };
        assert_eq!(
            OracleReward::compute(
                "run-conf",
                &ruchy_bad_conf,
                &clean_shacl(),
                &RewardWeights::default()
            ),
            Err(OracleError::InvalidBps {
                field: "diagnostic.confidence_bps",
                value: 10_001,
            })
        );
    }

    #[test]
    fn collects_all_rejection_reasons_in_canonical_order() {
        let mut t = sample_task("t-all");
        t.judged = false;
        t.contaminated = true;
        let ruchy = RuchyChannelReport {
            diagnostics: Vec::new(),
            eval_tasks: vec![t],
        };
        let shacl = ValidationReport {
            conforms: false,
            results: vec![ShaclResult {
                shape_id: "sh:Rule".to_owned(),
                focus_node: "ruchy:fn/x".to_owned(),
                severity: ShaclSeverity::Violation,
                message: "violated".to_owned(),
            }],
        };
        let reward = OracleReward::compute("run-all", &ruchy, &shacl, &RewardWeights::default())
            .expect("compute");
        assert_eq!(reward.verdict, OracleVerdict::Rejected);
        assert_eq!(reward.final_reward_bps, 0);
        assert_eq!(
            reward.rejection_reasons,
            vec![
                RejectionReason::UnjudgedTask { count: 1 },
                RejectionReason::ContaminatedTask { count: 1 },
                RejectionReason::ShaclViolation {
                    violation_count: 1,
                    conforms: false,
                },
            ]
        );
    }

    #[test]
    fn different_weights_produce_different_receipt_digests() {
        let (ruchy, shacl, default_weights) = fixture_clean_accepted();
        let alt_weights = RewardWeights {
            eval_pass_weight_bps: 10_000,
            cot_weight_bps: 0,
            speedup_weight_bps: 0,
            shacl_weight_bps: 0,
            shacl_warning_penalty_bps: 0,
            shacl_info_penalty_bps: 0,
            diag_error_penalty_bps: 0,
            diag_warning_penalty_bps: 0,
            diag_note_penalty_bps: 0,
        };
        let r1 = OracleReward::compute("bind-weights", &ruchy, &shacl, &default_weights)
            .expect("default");
        let r2 = OracleReward::compute("bind-weights", &ruchy, &shacl, &alt_weights).expect("alt");
        assert_eq!(r1.final_reward_bps, r2.final_reward_bps);
        assert_ne!(
            r1.receipt_sha256, r2.receipt_sha256,
            "weights must be cryptographically bound in receipt_sha256"
        );
    }
}
