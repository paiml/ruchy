//! Core schema, bounds, and strict validation for side-by-side self-check reports.

use std::collections::BTreeSet;
use std::fmt;

/// Maximum number of comparison cases permitted in a single report.
pub const MAX_CASES: usize = 256;
/// Maximum source code size in bytes per code pane (64 KiB).
pub const MAX_SOURCE_BYTES: usize = 64 * 1024;
/// Maximum number of rejected candidate entries per case explanation.
pub const MAX_CANDIDATES: usize = 64;
/// Maximum length in bytes of a case identifier.
pub const MAX_ID_LEN: usize = 128;
/// Maximum length in bytes of a case title.
pub const MAX_TITLE_LEN: usize = 256;
/// Maximum length in bytes of provenance or explanation text fields.
pub const MAX_TEXT_LEN: usize = 512;

/// Mandatory disclaimer separating browser/WASM timings from native timings.
pub const BROWSER_NATIVE_DISCLAIMER: &str = "Browser/WASM timings reflect sandboxed web runtime execution and do not predict native machine-code speed; native and browser timings are labelled separately.";

/// Category of comparison benchmark in the self-check catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ComparisonSet {
    /// Core Ruchy mathematical kernels (activations, interpolation, transcendentals).
    RuchyMath,
    /// Array and ASCII text scan/reduction loops.
    ArrayTextLoops,
    /// Audio DSP and color-space conversion kernels.
    AudioColor,
    /// Comparisons against external crate implementations.
    ExternalCrate,
}

impl ComparisonSet {
    /// Canonical lowercase identifier tag for JSON and HTML attributes.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::RuchyMath => "ruchy-math",
            Self::ArrayTextLoops => "array-text-loops",
            Self::AudioColor => "audio-color",
            Self::ExternalCrate => "external-crate",
        }
    }

    /// Human-readable display title.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::RuchyMath => "Ruchy Math",
            Self::ArrayTextLoops => "Array & Text Loops",
            Self::AudioColor => "Audio & Color",
            Self::ExternalCrate => "External Crate",
        }
    }
}

/// First-class comparison outcome: wins, ties, and losses are all reported honestly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    /// Ruchy-emitted Rust outperforms plain Rust.
    Win,
    /// Ruchy-emitted Rust matches plain Rust within noise/tie tolerance.
    Tie,
    /// Plain Rust outperforms Ruchy-emitted Rust.
    Loss,
}

impl Outcome {
    /// Canonical lowercase tag.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Win => "win",
            Self::Tie => "tie",
            Self::Loss => "loss",
        }
    }

    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Win => "Win",
            Self::Tie => "Tie",
            Self::Loss => "Loss",
        }
    }
}

/// Host and toolchain provenance recorded on every self-check report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostProvenance {
    /// Target architecture description (for example `x86_64-linux` or `aarch64-linux`).
    pub host_arch: String,
    /// UTC date string when measurements were recorded (for example `2026-12-31`).
    pub date_utc: String,
    /// Compiler version string (for example `rustc 1.91.0`).
    pub compiler_version: String,
}

/// Separated native and optional browser/WASM timing measurements in nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimingRecord {
    /// Native execution time per iteration/batch in nanoseconds (must be `> 0`).
    pub native_ns: u64,
    /// Optional browser/WASM execution time in nanoseconds (when present, must be `> 0`).
    pub wasm_ns: Option<u64>,
}

/// Machine-level and proof-level explanation of why a case won, tied, or lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explanation {
    /// Retired/estimated instruction count for the plain Rust baseline (must be `> 0`).
    pub instruction_count_plain: u64,
    /// Retired/estimated instruction count for Ruchy-emitted Rust (must be `> 0`).
    pub instruction_count_ruchy: u64,
    /// Optional name or summary of the formal proof that allowed omitting checks.
    pub omitted_checks_proof: Option<String>,
    /// Whether the emitted inner loop auto-vectorized.
    pub vectorized: bool,
    /// Candidate transformations considered and rejected by the optimizer/judge.
    pub rejected_candidates: Vec<String>,
}

impl Explanation {
    /// Instruction-count speedup ratio (`plain / ruchy`). Values `> 1.0` favor Ruchy.
    #[must_use]
    pub fn speedup_ratio(&self) -> f64 {
        if self.instruction_count_ruchy == 0 {
            return 0.0;
        }
        self.instruction_count_plain as f64 / self.instruction_count_ruchy as f64
    }
}

/// A single side-by-side comparison case between plain Rust and Ruchy-emitted Rust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparisonCase {
    /// Unique ASCII identifier (`[A-Za-z0-9._:-]`).
    pub id: String,
    /// Benchmark set category.
    pub set: ComparisonSet,
    /// Human-readable case title.
    pub title: String,
    /// Handwritten plain Rust baseline source.
    pub plain_rust: String,
    /// Ruchy source code.
    pub ruchy_source: String,
    /// Rust code emitted by `ruchy transpile`.
    pub ruchy_emitted_rust: String,
    /// Whether plain Rust and Ruchy-emitted Rust matched bit-for-bit on the verification grid.
    pub bit_exact: bool,
    /// Honest outcome classification (`Win`, `Tie`, or `Loss`).
    pub outcome: Outcome,
    /// Separated native and optional browser/WASM timing measurements.
    pub timing: TimingRecord,
    /// Instruction counts, formal proofs, vectorization status, and rejected candidates.
    pub explanation: Explanation,
}

/// Complete self-check comparison report with provenance and validated cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfCheckReport {
    /// Host architecture, UTC date, and compiler provenance.
    pub provenance: HostProvenance,
    /// Ordered comparison cases.
    pub cases: Vec<ComparisonCase>,
}

/// Errors produced by validation, bit-exact verification, or report rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfCheckError {
    /// A required string field was empty or whitespace-only.
    EmptyField {
        /// Field name.
        field: &'static str,
    },
    /// A case identifier contained disallowed characters.
    InvalidId {
        /// Offending identifier.
        id: String,
    },
    /// Two cases shared the same identifier.
    DuplicateId {
        /// Duplicate identifier.
        id: String,
    },
    /// A bounded size or count limit was exceeded.
    LimitExceeded {
        /// Field or artifact name.
        field: &'static str,
        /// Observed size or count.
        actual: usize,
        /// Maximum permitted size or count.
        max: usize,
    },
    /// A timing value was zero.
    InvalidTiming {
        /// Case identifier.
        case_id: String,
        /// Timing field name.
        field: &'static str,
    },
    /// An instruction count was zero.
    InvalidInstructionCount {
        /// Case identifier.
        case_id: String,
        /// Instruction-count field name.
        field: &'static str,
    },
    /// A bit-exact kernel verification failed on an input element.
    BitMismatch {
        /// Index in the verification grid.
        index: usize,
        /// Expected bit representation or value description.
        expected: String,
        /// Observed bit representation or value description.
        actual: String,
    },
}

impl fmt::Display for SelfCheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField { field } => write!(f, "required field `{field}` must not be empty"),
            Self::InvalidId { id } => write!(
                f,
                "invalid case id `{id}` (allowed: non-empty ASCII [A-Za-z0-9._:-])"
            ),
            Self::DuplicateId { id } => write!(f, "duplicate case id `{id}`"),
            Self::LimitExceeded { field, actual, max } => {
                write!(f, "limit exceeded for `{field}`: {actual} > {max}")
            }
            Self::InvalidTiming { case_id, field } => {
                write!(f, "case `{case_id}` has zero timing for `{field}`")
            }
            Self::InvalidInstructionCount { case_id, field } => {
                write!(
                    f,
                    "case `{case_id}` has zero instruction count for `{field}`"
                )
            }
            Self::BitMismatch {
                index,
                expected,
                actual,
            } => write!(
                f,
                "bit-exact mismatch at index {index}: expected {expected}, got {actual}"
            ),
        }
    }
}

impl std::error::Error for SelfCheckError {}

impl SelfCheckReport {
    /// Strictly validate provenance, case uniqueness, bounds, and non-zero metrics.
    pub fn validate(&self) -> Result<(), SelfCheckError> {
        validate_text(
            "provenance.host_arch",
            &self.provenance.host_arch,
            MAX_TEXT_LEN,
        )?;
        validate_text(
            "provenance.date_utc",
            &self.provenance.date_utc,
            MAX_TEXT_LEN,
        )?;
        validate_text(
            "provenance.compiler_version",
            &self.provenance.compiler_version,
            MAX_TEXT_LEN,
        )?;

        if self.cases.is_empty() {
            return Err(SelfCheckError::EmptyField { field: "cases" });
        }
        if self.cases.len() > MAX_CASES {
            return Err(SelfCheckError::LimitExceeded {
                field: "cases",
                actual: self.cases.len(),
                max: MAX_CASES,
            });
        }

        let mut seen = BTreeSet::new();
        for case in &self.cases {
            validate_case(case, &mut seen)?;
        }
        Ok(())
    }

    /// Count `(wins, ties, losses)` across all cases in this report.
    #[must_use]
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut wins = 0;
        let mut ties = 0;
        let mut losses = 0;
        for case in &self.cases {
            match case.outcome {
                Outcome::Win => wins += 1,
                Outcome::Tie => ties += 1,
                Outcome::Loss => losses += 1,
            }
        }
        (wins, ties, losses)
    }
}

fn validate_case<'a>(
    case: &'a ComparisonCase,
    seen: &mut BTreeSet<&'a str>,
) -> Result<(), SelfCheckError> {
    validate_id(&case.id)?;
    if !seen.insert(case.id.as_str()) {
        return Err(SelfCheckError::DuplicateId {
            id: case.id.clone(),
        });
    }
    validate_text("case.title", &case.title, MAX_TITLE_LEN)?;
    validate_source("case.plain_rust", &case.plain_rust)?;
    validate_source("case.ruchy_source", &case.ruchy_source)?;
    validate_source("case.ruchy_emitted_rust", &case.ruchy_emitted_rust)?;
    validate_timing(&case.id, case.timing)?;
    validate_explanation(&case.id, &case.explanation)
}

fn validate_id(id: &str) -> Result<(), SelfCheckError> {
    if id.is_empty() {
        return Err(SelfCheckError::EmptyField { field: "case.id" });
    }
    if id.len() > MAX_ID_LEN {
        return Err(SelfCheckError::LimitExceeded {
            field: "case.id",
            actual: id.len(),
            max: MAX_ID_LEN,
        });
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(SelfCheckError::InvalidId { id: id.to_string() });
    }
    Ok(())
}

/// Return `true` for ASCII C0 controls (other than `\n`/`\t`), DEL, C1 controls,
/// and Unicode bidirectional override/isolate controls.
pub(crate) fn is_stripped_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{0000}'..='\u{0008}'
            | '\u{000B}'..='\u{001F}'
            | '\u{007F}'..='\u{009F}'
            | '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

fn has_visible_content(value: &str) -> bool {
    value
        .chars()
        .any(|c| !c.is_whitespace() && !is_stripped_control(c))
}

fn validate_text(field: &'static str, value: &str, max: usize) -> Result<(), SelfCheckError> {
    if !has_visible_content(value) {
        return Err(SelfCheckError::EmptyField { field });
    }
    if value.len() > max {
        return Err(SelfCheckError::LimitExceeded {
            field,
            actual: value.len(),
            max,
        });
    }
    Ok(())
}

fn validate_source(field: &'static str, value: &str) -> Result<(), SelfCheckError> {
    if !has_visible_content(value) {
        return Err(SelfCheckError::EmptyField { field });
    }
    if value.len() > MAX_SOURCE_BYTES {
        return Err(SelfCheckError::LimitExceeded {
            field,
            actual: value.len(),
            max: MAX_SOURCE_BYTES,
        });
    }
    Ok(())
}

fn validate_timing(case_id: &str, timing: TimingRecord) -> Result<(), SelfCheckError> {
    if timing.native_ns == 0 {
        return Err(SelfCheckError::InvalidTiming {
            case_id: case_id.to_string(),
            field: "timing.native_ns",
        });
    }
    if timing.wasm_ns == Some(0) {
        return Err(SelfCheckError::InvalidTiming {
            case_id: case_id.to_string(),
            field: "timing.wasm_ns",
        });
    }
    Ok(())
}

fn validate_explanation(case_id: &str, exp: &Explanation) -> Result<(), SelfCheckError> {
    if exp.instruction_count_plain == 0 {
        return Err(SelfCheckError::InvalidInstructionCount {
            case_id: case_id.to_string(),
            field: "explanation.instruction_count_plain",
        });
    }
    if exp.instruction_count_ruchy == 0 {
        return Err(SelfCheckError::InvalidInstructionCount {
            case_id: case_id.to_string(),
            field: "explanation.instruction_count_ruchy",
        });
    }
    if let Some(proof) = &exp.omitted_checks_proof {
        validate_text("explanation.omitted_checks_proof", proof, MAX_TEXT_LEN)?;
    }
    if exp.rejected_candidates.len() > MAX_CANDIDATES {
        return Err(SelfCheckError::LimitExceeded {
            field: "explanation.rejected_candidates",
            actual: exp.rejected_candidates.len(),
            max: MAX_CANDIDATES,
        });
    }
    for cand in &exp.rejected_candidates {
        validate_text("explanation.rejected_candidates[]", cand, MAX_TEXT_LEN)?;
    }
    Ok(())
}
