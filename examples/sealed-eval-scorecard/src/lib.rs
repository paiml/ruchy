//! Deterministic once-only sealed final evaluation scorecard engine (Refs #767).
//!
//! Computes overflow/underflow-safe log-space geometric means, `pass@1`,
//! thresholded speedup counts (`>= 1.05x` and `>= 1.15x`), `mean8_gm`,
//! head-to-head `(wins, losses, ties)` records, and a canonical streaming
//! SHA-256 receipt digest over sorted task rows.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeSet;
use std::fmt;

/// Default deterministic head-to-head tie tolerance.
pub const DEFAULT_TIE_EPS: f64 = 1e-9;

/// Minimum `try0_speedup` required to count as a `pass@1` success.
pub const PASS_AT_1_THRESHOLD: f64 = 1.05;

/// Minimum `best_of_8_speedup` required to count toward `faster_105`.
pub const FASTER_105_THRESHOLD: f64 = 1.05;

/// Minimum `best_of_8_speedup` required to count toward `faster_115`.
pub const FASTER_115_THRESHOLD: f64 = 1.15;

/// Maximum byte length permitted for rendered JSON or Markdown reports.
pub const MAX_REPORT_BYTES: usize = 65_536;

/// Maximum UTF-8 byte length permitted for a single `task_id`.
pub const MAX_TASK_ID_LEN: usize = 128;

/// Domain separation prefix for the canonical SHA-256 receipt stream.
const RECEIPT_DOMAIN_PREFIX: &[u8] = b"ruchy.sealed-eval-scorecard.v1\0";

/// Per-task evaluation measurements for a sealed benchmark suite.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskScore {
    /// Unique identifier for the sealed evaluation task.
    pub task_id: String,
    /// Whether this task belongs to the trainable subset.
    pub trainable: bool,
    /// Speedup achieved on the first attempt (`try0`).
    pub try0_speedup: f64,
    /// Best speedup achieved across 8 attempts.
    pub best_of_8_speedup: f64,
    /// Mean speedup across 8 attempts.
    pub mean8_speedup: f64,
    /// Baseline reference speedup for head-to-head comparison.
    pub baseline_speedup: f64,
    /// Search reference speedup for head-to-head comparison.
    pub search_speedup: f64,
    /// Whether this task has been judged; unjudged tasks fail the gate.
    pub judged: bool,
}

/// Deterministic head-to-head comparison tally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadToHead {
    /// Number of tasks strictly beating the opponent beyond `tie_eps`.
    pub wins: usize,
    /// Number of tasks strictly trailing the opponent beyond `tie_eps`.
    pub losses: usize,
    /// Number of tasks within `tie_eps` (inclusive) of the opponent.
    pub ties: usize,
}

impl HeadToHead {
    /// Returns the total number of compared tasks (`wins + losses + ties`).
    #[must_use]
    pub fn total(&self) -> usize {
        self.wins + self.losses + self.ties
    }
}

/// Errors returned during scorecard validation, computation, or rendering.
#[derive(Debug, Clone, PartialEq)]
pub enum ScorecardError {
    /// The input task slice was empty (anti-vacuity gate).
    EmptySuite,
    /// The tie tolerance was negative or non-finite.
    InvalidTieEps(f64),
    /// A `task_id` (or training split ID) failed hygiene validation.
    InvalidTaskId {
        /// The offending identifier.
        task_id: String,
        /// Human-readable reason for rejection.
        reason: &'static str,
    },
    /// Two tasks shared the same `task_id`.
    DuplicateTaskId(String),
    /// A sealed task appeared in `train_task_ids` (cross-split contamination).
    ContaminatedTaskId(String),
    /// One or more tasks had `judged == false`.
    UnjudgedTasks {
        /// Total count of unjudged tasks in the suite.
        count: usize,
        /// First offending `task_id` encountered.
        first_task_id: String,
    },
    /// A speedup field was non-finite or `<= 0.0`.
    InvalidSpeedup {
        /// Identifier of the task containing the bad speedup.
        task_id: String,
        /// Name of the offending speedup field.
        field: &'static str,
        /// The invalid numeric value.
        value: f64,
    },
    /// A rendered report exceeded the configured byte budget.
    ReportTooLarge {
        /// Maximum allowed byte length.
        limit: usize,
    },
    /// An internal self-verification invariant failed.
    VerificationFailed(&'static str),
}

impl fmt::Display for ScorecardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySuite => write!(f, "sealed evaluation suite must not be empty"),
            Self::InvalidTieEps(eps) => {
                write!(f, "tie_eps must be finite and >= 0.0, got {eps}")
            }
            Self::InvalidTaskId { task_id, reason } => {
                write!(f, "invalid task_id {:?}: {reason}", task_id)
            }
            Self::DuplicateTaskId(id) => write!(f, "duplicate task_id: {id:?}"),
            Self::ContaminatedTaskId(id) => {
                write!(f, "cross-split contamination: task_id {id:?} is in train_task_ids")
            }
            Self::UnjudgedTasks {
                count,
                first_task_id,
            } => write!(
                f,
                "zero-unjudged gate failed: {count} unjudged task(s), first={first_task_id:?}"
            ),
            Self::InvalidSpeedup {
                task_id,
                field,
                value,
            } => write!(
                f,
                "invalid speedup for task {task_id:?} field {field}: {value} (must be finite and > 0.0)"
            ),
            Self::ReportTooLarge { limit } => {
                write!(f, "rendered report exceeded byte limit ({limit} bytes)")
            }
            Self::VerificationFailed(msg) => write!(f, "self-verification failed: {msg}"),
        }
    }
}

impl std::error::Error for ScorecardError {}

/// Canonical, immutable, verified sealed evaluation scorecard.
///
/// All fields are encapsulated behind read-only accessors so computed metrics
/// and the canonical SHA-256 receipt digest cannot be tampered with after
/// [`SealedScorecard::compute`] succeeds.
#[derive(Debug, Clone, PartialEq)]
pub struct SealedScorecard {
    total_tasks: usize,
    trainable_tasks: usize,
    unjudged_tasks: usize,
    tie_eps: f64,
    pass_at_1_count: usize,
    pass_at_1: f64,
    faster_105: usize,
    faster_115: usize,
    geomean_all: f64,
    geomean_trainable: Option<f64>,
    mean8_gm: f64,
    h2h_vs_baseline: HeadToHead,
    h2h_vs_search: HeadToHead,
    receipt_sha256: String,
    tasks: Vec<TaskScore>,
}

impl SealedScorecard {
    /// Validates all integrity gates and computes a deterministic sealed scorecard.
    ///
    /// # Errors
    ///
    /// Returns [`ScorecardError`] if:
    /// - `tasks` is empty (anti-vacuity),
    /// - `tie_eps` is negative or non-finite,
    /// - any `task_id` or `train_task_ids` entry is empty, overlong, or contains
    ///   whitespace, control characters, line/paragraph separators, or Bidi controls,
    /// - any `task_id` is duplicated,
    /// - any `task_id` appears in `train_task_ids` (cross-split contamination),
    /// - any task has `judged == false` (`unjudged > 0`), or
    /// - any speedup value is non-finite or `<= 0.0`.
    pub fn compute(
        tasks: &[TaskScore],
        train_task_ids: &[&str],
        tie_eps: f64,
    ) -> Result<Self, ScorecardError> {
        let tie_eps = validate_inputs(tasks, train_task_ids, tie_eps)?;
        let mut sorted_tasks = tasks.to_vec();
        sorted_tasks.sort_by(|a, b| a.task_id.cmp(&b.task_id));
        Ok(aggregate_sorted_tasks(sorted_tasks, tie_eps))
    }

    /// Returns the total number of evaluated tasks.
    #[must_use]
    pub fn total_tasks(&self) -> usize {
        self.total_tasks
    }

    /// Returns the number of tasks with `trainable == true`.
    #[must_use]
    pub fn trainable_tasks(&self) -> usize {
        self.trainable_tasks
    }

    /// Returns the number of unjudged tasks (always `0` on a valid scorecard).
    #[must_use]
    pub fn unjudged_tasks(&self) -> usize {
        self.unjudged_tasks
    }

    /// Returns the canonicalized tie tolerance used for head-to-head tallies.
    #[must_use]
    pub fn tie_eps(&self) -> f64 {
        self.tie_eps
    }

    /// Returns the number of tasks with `try0_speedup >= 1.05`.
    #[must_use]
    pub fn pass_at_1_count(&self) -> usize {
        self.pass_at_1_count
    }

    /// Returns the fraction of tasks passing `try0_speedup >= 1.05`.
    #[must_use]
    pub fn pass_at_1(&self) -> f64 {
        self.pass_at_1
    }

    /// Returns the number of tasks with `best_of_8_speedup >= 1.05`.
    #[must_use]
    pub fn faster_105(&self) -> usize {
        self.faster_105
    }

    /// Returns the number of tasks with `best_of_8_speedup >= 1.15`.
    #[must_use]
    pub fn faster_115(&self) -> usize {
        self.faster_115
    }

    /// Returns the log-space geometric mean of `best_of_8_speedup` across all tasks.
    #[must_use]
    pub fn geomean_all(&self) -> f64 {
        self.geomean_all
    }

    /// Returns the log-space geometric mean of `best_of_8_speedup` across trainable tasks,
    /// or `None` when zero tasks are marked `trainable`.
    #[must_use]
    pub fn geomean_trainable(&self) -> Option<f64> {
        self.geomean_trainable
    }

    /// Returns the log-space geometric mean of `mean8_speedup` across all tasks.
    #[must_use]
    pub fn mean8_gm(&self) -> f64 {
        self.mean8_gm
    }

    /// Returns the head-to-head record of `best_of_8_speedup` versus `baseline_speedup`.
    #[must_use]
    pub fn h2h_vs_baseline(&self) -> HeadToHead {
        self.h2h_vs_baseline
    }

    /// Returns the head-to-head record of `best_of_8_speedup` versus `search_speedup`.
    #[must_use]
    pub fn h2h_vs_search(&self) -> HeadToHead {
        self.h2h_vs_search
    }

    /// Returns the canonical 64-character lowercase hex SHA-256 receipt digest.
    #[must_use]
    pub fn receipt_sha256(&self) -> &str {
        &self.receipt_sha256
    }

    /// Returns the canonically sorted task rows included in this scorecard.
    #[must_use]
    pub fn tasks(&self) -> &[TaskScore] {
        &self.tasks
    }

    /// Renders a deterministic RFC 8259 JSON report capped at [`MAX_REPORT_BYTES`].
    ///
    /// # Errors
    ///
    /// Returns [`ScorecardError::ReportTooLarge`] if the output would exceed
    /// [`MAX_REPORT_BYTES`].
    pub fn render_json(&self) -> Result<String, ScorecardError> {
        self.render_json_with_limit(MAX_REPORT_BYTES)
    }

    /// Renders a deterministic CommonMark Markdown report capped at [`MAX_REPORT_BYTES`].
    ///
    /// # Errors
    ///
    /// Returns [`ScorecardError::ReportTooLarge`] if the output would exceed
    /// [`MAX_REPORT_BYTES`].
    pub fn render_markdown(&self) -> Result<String, ScorecardError> {
        self.render_markdown_with_limit(MAX_REPORT_BYTES)
    }

    fn render_json_with_limit(&self, limit: usize) -> Result<String, ScorecardError> {
        let mut w = BoundedWriter::new(limit);
        w.push_str("{\n")?;
        w.push_str("  \"schema\": \"ruchy.sealed-eval-scorecard.v1\",\n")?;
        w.push_str("  \"receipt_sha256\": ")?;
        write_json_string(&mut w, &self.receipt_sha256)?;
        w.push_str(",\n")?;
        w.push_str("  \"total_tasks\": ")?;
        w.push_str(&self.total_tasks.to_string())?;
        w.push_str(",\n")?;
        w.push_str("  \"trainable_tasks\": ")?;
        w.push_str(&self.trainable_tasks.to_string())?;
        w.push_str(",\n")?;
        w.push_str("  \"unjudged_tasks\": ")?;
        w.push_str(&self.unjudged_tasks.to_string())?;
        w.push_str(",\n")?;
        w.push_str("  \"tie_eps\": ")?;
        w.push_str(&format_json_f64(self.tie_eps)?)?;
        w.push_str(",\n")?;
        w.push_str("  \"pass_at_1_count\": ")?;
        w.push_str(&self.pass_at_1_count.to_string())?;
        w.push_str(",\n")?;
        w.push_str("  \"pass_at_1\": ")?;
        w.push_str(&format_json_f64(self.pass_at_1)?)?;
        w.push_str(",\n")?;
        w.push_str("  \"faster_105\": ")?;
        w.push_str(&self.faster_105.to_string())?;
        w.push_str(",\n")?;
        w.push_str("  \"faster_115\": ")?;
        w.push_str(&self.faster_115.to_string())?;
        w.push_str(",\n")?;
        w.push_str("  \"geomean_all\": ")?;
        w.push_str(&format_json_f64(self.geomean_all)?)?;
        w.push_str(",\n")?;
        w.push_str("  \"geomean_trainable\": ")?;
        match self.geomean_trainable {
            Some(v) => w.push_str(&format_json_f64(v)?)?,
            None => w.push_str("null")?,
        }
        w.push_str(",\n")?;
        w.push_str("  \"mean8_gm\": ")?;
        w.push_str(&format_json_f64(self.mean8_gm)?)?;
        w.push_str(",\n")?;
        w.push_str("  \"h2h_vs_baseline\": ")?;
        write_json_h2h(&mut w, self.h2h_vs_baseline)?;
        w.push_str(",\n")?;
        w.push_str("  \"h2h_vs_search\": ")?;
        write_json_h2h(&mut w, self.h2h_vs_search)?;
        w.push_str(",\n")?;
        w.push_str("  \"tasks\": [\n")?;

        for (idx, task) in self.tasks.iter().enumerate() {
            write_json_task(&mut w, task, idx + 1 < self.tasks.len())?;
        }

        w.push_str("  ]\n")?;
        w.push_str("}\n")?;
        Ok(w.into_string())
    }

    fn render_markdown_with_limit(&self, limit: usize) -> Result<String, ScorecardError> {
        let mut w = BoundedWriter::new(limit);
        w.push_str("# Sealed Final Evaluation Scorecard\n\n")?;
        w.push_str("| Metric | Value |\n")?;
        w.push_str("| --- | --- |\n")?;

        w.push_str("| `receipt_sha256` | `")?;
        w.push_str(&self.receipt_sha256)?;
        w.push_str("` |\n")?;

        w.push_str("| `total_tasks` | ")?;
        w.push_str(&self.total_tasks.to_string())?;
        w.push_str(" |\n")?;

        w.push_str("| `trainable_tasks` | ")?;
        w.push_str(&self.trainable_tasks.to_string())?;
        w.push_str(" |\n")?;

        w.push_str("| `unjudged_tasks` | ")?;
        w.push_str(&self.unjudged_tasks.to_string())?;
        w.push_str(" |\n")?;

        w.push_str("| `tie_eps` | ")?;
        w.push_str(&format_markdown_f64(self.tie_eps)?)?;
        w.push_str(" |\n")?;

        w.push_str("| `pass@1` | ")?;
        w.push_str(&format_markdown_f64(self.pass_at_1)?)?;
        w.push_str(" (")?;
        w.push_str(&self.pass_at_1_count.to_string())?;
        w.push_str("/")?;
        w.push_str(&self.total_tasks.to_string())?;
        w.push_str(") |\n")?;

        w.push_str("| `faster_105` | ")?;
        w.push_str(&self.faster_105.to_string())?;
        w.push_str(" |\n")?;

        w.push_str("| `faster_115` | ")?;
        w.push_str(&self.faster_115.to_string())?;
        w.push_str(" |\n")?;

        w.push_str("| `geomean_all` | ")?;
        w.push_str(&format_markdown_f64(self.geomean_all)?)?;
        w.push_str(" |\n")?;

        w.push_str("| `geomean_trainable` | ")?;
        match self.geomean_trainable {
            Some(v) => w.push_str(&format_markdown_f64(v)?)?,
            None => w.push_str("n/a")?,
        }
        w.push_str(" |\n")?;

        w.push_str("| `mean8_gm` | ")?;
        w.push_str(&format_markdown_f64(self.mean8_gm)?)?;
        w.push_str(" |\n")?;

        w.push_str("| `h2h_vs_baseline` | ")?;
        write_markdown_h2h(&mut w, self.h2h_vs_baseline)?;
        w.push_str(" |\n")?;

        w.push_str("| `h2h_vs_search` | ")?;
        write_markdown_h2h(&mut w, self.h2h_vs_search)?;
        w.push_str(" |\n\n")?;

        w.push_str("## Tasks\n\n")?;
        w.push_str("| Task ID | Trainable | Try0 | Best-of-8 | Mean-8 | Baseline | Search |\n")?;
        w.push_str("| --- | --- | --- | --- | --- | --- | --- |\n")?;

        for task in &self.tasks {
            write_markdown_task(&mut w, task)?;
        }

        Ok(w.into_string())
    }
}

/// Returns the deterministic built-in reference sealed evaluation suite.
#[must_use]
pub fn reference_suite() -> Vec<TaskScore> {
    vec![
        TaskScore {
            task_id: "sealed-gemm-f32".into(),
            trainable: true,
            try0_speedup: 1.12,
            best_of_8_speedup: 1.24,
            mean8_speedup: 1.16,
            baseline_speedup: 1.00,
            search_speedup: 1.20,
            judged: true,
        },
        TaskScore {
            task_id: "sealed-layernorm-f32".into(),
            trainable: true,
            try0_speedup: 1.08,
            best_of_8_speedup: 1.18,
            mean8_speedup: 1.11,
            baseline_speedup: 1.02,
            search_speedup: 1.18,
            judged: true,
        },
        TaskScore {
            task_id: "sealed-softmax-f32".into(),
            trainable: true,
            try0_speedup: 0.99,
            best_of_8_speedup: 1.07,
            mean8_speedup: 1.03,
            baseline_speedup: 1.04,
            search_speedup: 1.10,
            judged: true,
        },
        TaskScore {
            task_id: "sealed-fft-radix2".into(),
            trainable: false,
            try0_speedup: 1.06,
            best_of_8_speedup: 1.14,
            mean8_speedup: 1.09,
            baseline_speedup: 1.05,
            search_speedup: 1.12,
            judged: true,
        },
        TaskScore {
            task_id: "sealed-spmv-csr".into(),
            trainable: false,
            try0_speedup: 1.01,
            best_of_8_speedup: 1.03,
            mean8_speedup: 1.01,
            baseline_speedup: 1.03,
            search_speedup: 1.06,
            judged: true,
        },
        TaskScore {
            task_id: "sealed-reduce-sum".into(),
            trainable: true,
            try0_speedup: 1.18,
            best_of_8_speedup: 1.31,
            mean8_speedup: 1.22,
            baseline_speedup: 1.01,
            search_speedup: 1.25,
            judged: true,
        },
    ]
}

/// Returns the deterministic built-in training split IDs (disjoint from [`reference_suite`]).
#[must_use]
pub fn reference_train_ids() -> &'static [&'static str] {
    &[
        "train-gemm-small",
        "train-layernorm-small",
        "train-softmax-small",
        "train-reduce-small",
    ]
}

/// Runs full self-verification on the built-in sealed reference suite.
///
/// Checks integrity gates, permutation invariance of the canonical SHA-256
/// receipt digest, and bounded JSON/Markdown rendering.
///
/// # Errors
///
/// Returns [`ScorecardError`] if computation, rendering, or permutation
/// invariance verification fails.
pub fn verify_all() -> Result<SealedScorecard, ScorecardError> {
    let suite = reference_suite();
    let train_ids = reference_train_ids();
    let card = SealedScorecard::compute(&suite, train_ids, DEFAULT_TIE_EPS)?;

    let mut reversed = suite;
    reversed.reverse();
    let card_rev = SealedScorecard::compute(&reversed, train_ids, DEFAULT_TIE_EPS)?;

    if card.receipt_sha256 != card_rev.receipt_sha256 {
        return Err(ScorecardError::VerificationFailed(
            "receipt_sha256 must be invariant under task reordering",
        ));
    }
    if card.geomean_all.to_bits() != card_rev.geomean_all.to_bits()
        || card.mean8_gm.to_bits() != card_rev.mean8_gm.to_bits()
        || card.h2h_vs_baseline != card_rev.h2h_vs_baseline
        || card.h2h_vs_search != card_rev.h2h_vs_search
    {
        return Err(ScorecardError::VerificationFailed(
            "aggregate metrics must be bit-identical under task reordering",
        ));
    }

    let json = card.render_json()?;
    let md = card.render_markdown()?;
    if json.is_empty() || md.is_empty() {
        return Err(ScorecardError::VerificationFailed(
            "rendered reports must be non-empty",
        ));
    }
    if json != card_rev.render_json()? || md != card_rev.render_markdown()? {
        return Err(ScorecardError::VerificationFailed(
            "rendered reports must be byte-identical under task reordering",
        ));
    }

    Ok(card)
}

/// Escapes a string into an RFC 8259 JSON string literal (without outer quotes),
/// escaping C0, DEL, C1, LS, PS, and Bidi control characters.
///
/// # Errors
///
/// Returns [`ScorecardError::ReportTooLarge`] if the escaped result would exceed `limit`.
pub fn escape_json_str(input: &str, limit: usize) -> Result<String, ScorecardError> {
    let mut w = BoundedWriter::new(limit);
    write_json_escaped_inner(&mut w, input)?;
    Ok(w.into_string())
}

/// Escapes a string for safe CommonMark table/inline rendering,
/// escaping Markdown metacharacters as well as C0, DEL, C1, LS, PS, and Bidi controls.
///
/// # Errors
///
/// Returns [`ScorecardError::ReportTooLarge`] if the escaped result would exceed `limit`.
pub fn escape_markdown_str(input: &str, limit: usize) -> Result<String, ScorecardError> {
    let mut w = BoundedWriter::new(limit);
    write_markdown_escaped(&mut w, input)?;
    Ok(w.into_string())
}

fn validate_inputs(
    tasks: &[TaskScore],
    train_task_ids: &[&str],
    tie_eps: f64,
) -> Result<f64, ScorecardError> {
    if tasks.is_empty() {
        return Err(ScorecardError::EmptySuite);
    }
    if !tie_eps.is_finite() || tie_eps < 0.0 {
        return Err(ScorecardError::InvalidTieEps(tie_eps));
    }

    let mut train_set = BTreeSet::new();
    for &train_id in train_task_ids {
        validate_task_id(train_id)?;
        train_set.insert(train_id);
    }

    let mut seen_ids = BTreeSet::new();
    let mut unjudged_count = 0usize;
    let mut first_unjudged: Option<String> = None;

    for task in tasks {
        validate_task_fields(task, &train_set, &mut seen_ids)?;
        if !task.judged {
            unjudged_count += 1;
            if first_unjudged.is_none() {
                first_unjudged = Some(task.task_id.clone());
            }
        }
    }

    if let Some(first_task_id) = first_unjudged {
        return Err(ScorecardError::UnjudgedTasks {
            count: unjudged_count,
            first_task_id,
        });
    }

    Ok(canonicalize_zero(tie_eps))
}

fn validate_task_fields<'a>(
    task: &'a TaskScore,
    train_set: &BTreeSet<&str>,
    seen_ids: &mut BTreeSet<&'a str>,
) -> Result<(), ScorecardError> {
    validate_task_id(&task.task_id)?;
    if !seen_ids.insert(task.task_id.as_str()) {
        return Err(ScorecardError::DuplicateTaskId(task.task_id.clone()));
    }
    if train_set.contains(task.task_id.as_str()) {
        return Err(ScorecardError::ContaminatedTaskId(task.task_id.clone()));
    }
    validate_speedup(&task.task_id, "try0_speedup", task.try0_speedup)?;
    validate_speedup(&task.task_id, "best_of_8_speedup", task.best_of_8_speedup)?;
    validate_speedup(&task.task_id, "mean8_speedup", task.mean8_speedup)?;
    validate_speedup(&task.task_id, "baseline_speedup", task.baseline_speedup)?;
    validate_speedup(&task.task_id, "search_speedup", task.search_speedup)?;
    Ok(())
}

fn aggregate_sorted_tasks(sorted_tasks: Vec<TaskScore>, tie_eps: f64) -> SealedScorecard {
    let total_tasks = sorted_tasks.len();
    let mut trainable_tasks = 0usize;
    let mut pass_at_1_count = 0usize;
    let mut faster_105 = 0usize;
    let mut faster_115 = 0usize;
    let mut best_all = Vec::with_capacity(total_tasks);
    let mut best_trainable = Vec::new();
    let mut mean8_all = Vec::with_capacity(total_tasks);
    let mut h2h_vs_baseline = HeadToHead {
        wins: 0,
        losses: 0,
        ties: 0,
    };
    let mut h2h_vs_search = HeadToHead {
        wins: 0,
        losses: 0,
        ties: 0,
    };

    let mut hasher = Sha256::new();
    hasher.update(RECEIPT_DOMAIN_PREFIX);
    hasher.update(&tie_eps.to_bits().to_le_bytes());
    hasher.update(&(total_tasks as u64).to_le_bytes());

    for task in &sorted_tasks {
        pass_at_1_count += usize::from(task.try0_speedup >= PASS_AT_1_THRESHOLD);
        faster_105 += usize::from(task.best_of_8_speedup >= FASTER_105_THRESHOLD);
        faster_115 += usize::from(task.best_of_8_speedup >= FASTER_115_THRESHOLD);

        best_all.push(task.best_of_8_speedup);
        if task.trainable {
            trainable_tasks += 1;
            best_trainable.push(task.best_of_8_speedup);
        }
        mean8_all.push(task.mean8_speedup);

        tally_h2h(
            task.best_of_8_speedup,
            task.baseline_speedup,
            tie_eps,
            &mut h2h_vs_baseline,
        );
        tally_h2h(
            task.best_of_8_speedup,
            task.search_speedup,
            tie_eps,
            &mut h2h_vs_search,
        );
        hash_canonical_task(&mut hasher, task);
    }

    let geomean_all = log_space_geomean(&best_all);
    let geomean_trainable =
        (!best_trainable.is_empty()).then(|| log_space_geomean(&best_trainable));
    let mean8_gm = log_space_geomean(&mean8_all);
    let pass_at_1 = (pass_at_1_count as f64) / (total_tasks as f64);
    let receipt_sha256 = to_lower_hex(&hasher.finalize());

    SealedScorecard {
        total_tasks,
        trainable_tasks,
        unjudged_tasks: 0,
        tie_eps,
        pass_at_1_count,
        pass_at_1,
        faster_105,
        faster_115,
        geomean_all,
        geomean_trainable,
        mean8_gm,
        h2h_vs_baseline,
        h2h_vs_search,
        receipt_sha256,
        tasks: sorted_tasks,
    }
}

/// Computes an overflow/underflow-safe geometric mean in shifted log-space.
///
/// Shifting by `max_ln` guarantees every shifted summand is `<= 0.0`, so the
/// mean log never exceeds `max_ln <= f64::MAX.ln()`, and clamping with
/// `.min(f64::MAX)` prevents 1-ULP upward rounding in `.exp()` from overflowing
/// to `f64::INFINITY`.
fn log_space_geomean(values: &[f64]) -> f64 {
    let mut max_ln = f64::NEG_INFINITY;
    for &v in values {
        let lv = v.ln();
        if lv > max_ln {
            max_ln = lv;
        }
    }
    let mut shifted = KahanSum::new();
    for &v in values {
        shifted.add(v.ln() - max_ln);
    }
    let mean_ln = max_ln + (shifted.total() / (values.len() as f64));
    mean_ln.exp().min(f64::MAX)
}

fn write_json_task(
    w: &mut BoundedWriter,
    task: &TaskScore,
    trailing_comma: bool,
) -> Result<(), ScorecardError> {
    w.push_str("    {\"task_id\": ")?;
    write_json_string(w, &task.task_id)?;
    w.push_str(", \"trainable\": ")?;
    w.push_str(if task.trainable { "true" } else { "false" })?;
    w.push_str(", \"try0_speedup\": ")?;
    w.push_str(&format_json_f64(task.try0_speedup)?)?;
    w.push_str(", \"best_of_8_speedup\": ")?;
    w.push_str(&format_json_f64(task.best_of_8_speedup)?)?;
    w.push_str(", \"mean8_speedup\": ")?;
    w.push_str(&format_json_f64(task.mean8_speedup)?)?;
    w.push_str(", \"baseline_speedup\": ")?;
    w.push_str(&format_json_f64(task.baseline_speedup)?)?;
    w.push_str(", \"search_speedup\": ")?;
    w.push_str(&format_json_f64(task.search_speedup)?)?;
    w.push_str(", \"judged\": ")?;
    w.push_str(if task.judged { "true" } else { "false" })?;
    w.push_str(if trailing_comma { "},\n" } else { "}\n" })
}

fn write_markdown_task(w: &mut BoundedWriter, task: &TaskScore) -> Result<(), ScorecardError> {
    w.push_str("| ")?;
    write_markdown_escaped(w, &task.task_id)?;
    w.push_str(" | ")?;
    w.push_str(if task.trainable { "yes" } else { "no" })?;
    w.push_str(" | ")?;
    w.push_str(&format_markdown_f64(task.try0_speedup)?)?;
    w.push_str(" | ")?;
    w.push_str(&format_markdown_f64(task.best_of_8_speedup)?)?;
    w.push_str(" | ")?;
    w.push_str(&format_markdown_f64(task.mean8_speedup)?)?;
    w.push_str(" | ")?;
    w.push_str(&format_markdown_f64(task.baseline_speedup)?)?;
    w.push_str(" | ")?;
    w.push_str(&format_markdown_f64(task.search_speedup)?)?;
    w.push_str(" |\n")
}

fn canonicalize_zero(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x
    }
}

fn is_control_or_bidi(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x034F
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x206F
            | 0xFEFF
            | 0xE0000..=0xE007F
    )
}

fn validate_task_id(task_id: &str) -> Result<(), ScorecardError> {
    if task_id.is_empty() {
        return Err(ScorecardError::InvalidTaskId {
            task_id: task_id.to_string(),
            reason: "must not be empty",
        });
    }
    if task_id.len() > MAX_TASK_ID_LEN {
        return Err(ScorecardError::InvalidTaskId {
            task_id: task_id.to_string(),
            reason: "exceeds MAX_TASK_ID_LEN",
        });
    }
    for c in task_id.chars() {
        if !c.is_ascii_graphic() {
            return Err(ScorecardError::InvalidTaskId {
                task_id: task_id.to_string(),
                reason: "must contain only printable non-whitespace ASCII characters",
            });
        }
    }
    Ok(())
}

fn validate_speedup(task_id: &str, field: &'static str, value: f64) -> Result<(), ScorecardError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(ScorecardError::InvalidSpeedup {
            task_id: task_id.to_string(),
            field,
            value,
        });
    }
    Ok(())
}

fn tally_h2h(candidate: f64, opponent: f64, tie_eps: f64, out: &mut HeadToHead) {
    let diff = candidate - opponent;
    if diff.abs() <= tie_eps {
        out.ties += 1;
    } else if diff > 0.0 {
        out.wins += 1;
    } else {
        out.losses += 1;
    }
}

fn hash_canonical_task(hasher: &mut Sha256, task: &TaskScore) {
    hasher.update(&(task.task_id.len() as u64).to_le_bytes());
    hasher.update(task.task_id.as_bytes());
    hasher.update(&[u8::from(task.trainable), u8::from(task.judged)]);
    hasher.update(&task.try0_speedup.to_bits().to_le_bytes());
    hasher.update(&task.best_of_8_speedup.to_bits().to_le_bytes());
    hasher.update(&task.mean8_speedup.to_bits().to_le_bytes());
    hasher.update(&task.baseline_speedup.to_bits().to_le_bytes());
    hasher.update(&task.search_speedup.to_bits().to_le_bytes());
}

fn format_json_f64(value: f64) -> Result<String, ScorecardError> {
    if !value.is_finite() {
        return Err(ScorecardError::VerificationFailed(
            "non-finite float cannot be formatted as RFC 8259 JSON",
        ));
    }
    let v = canonicalize_zero(value);
    Ok(format!("{v}"))
}

fn format_markdown_f64(value: f64) -> Result<String, ScorecardError> {
    if !value.is_finite() {
        return Err(ScorecardError::VerificationFailed(
            "non-finite float cannot be formatted in Markdown",
        ));
    }
    let v = canonicalize_zero(value);
    if v == 0.0 {
        return Ok("0.000000".to_string());
    }
    let abs = v.abs();
    if (1e-6..1e12).contains(&abs) {
        Ok(format!("{v:.6}"))
    } else {
        Ok(format!("{v:.6e}"))
    }
}

fn write_json_h2h(w: &mut BoundedWriter, h: HeadToHead) -> Result<(), ScorecardError> {
    w.push_str("{\"wins\": ")?;
    w.push_str(&h.wins.to_string())?;
    w.push_str(", \"losses\": ")?;
    w.push_str(&h.losses.to_string())?;
    w.push_str(", \"ties\": ")?;
    w.push_str(&h.ties.to_string())?;
    w.push_str("}")
}

fn write_markdown_h2h(w: &mut BoundedWriter, h: HeadToHead) -> Result<(), ScorecardError> {
    w.push_str(&h.wins.to_string())?;
    w.push_str("W / ")?;
    w.push_str(&h.losses.to_string())?;
    w.push_str("L / ")?;
    w.push_str(&h.ties.to_string())?;
    w.push_str("T")
}

fn write_json_string(w: &mut BoundedWriter, s: &str) -> Result<(), ScorecardError> {
    w.push_char('"')?;
    write_json_escaped_inner(w, s)?;
    w.push_char('"')
}

fn write_json_escaped_inner(w: &mut BoundedWriter, s: &str) -> Result<(), ScorecardError> {
    for c in s.chars() {
        match c {
            '"' => w.push_str("\\\"")?,
            '\\' => w.push_str("\\\\")?,
            '\u{0008}' => w.push_str("\\b")?,
            '\u{000C}' => w.push_str("\\f")?,
            '\n' => w.push_str("\\n")?,
            '\r' => w.push_str("\\r")?,
            '\t' => w.push_str("\\t")?,
            c if is_control_or_bidi(c) => {
                let code = c as u32;
                if code <= 0xFFFF {
                    let esc = format!("\\u{code:04x}");
                    w.push_str(&esc)?;
                } else {
                    let adjusted = code - 0x1_0000;
                    let high = 0xD800 + (adjusted >> 10);
                    let low = 0xDC00 + (adjusted & 0x3FF);
                    let esc = format!("\\u{high:04x}\\u{low:04x}");
                    w.push_str(&esc)?;
                }
            }
            c => w.push_char(c)?,
        }
    }
    Ok(())
}

fn write_markdown_escaped(w: &mut BoundedWriter, s: &str) -> Result<(), ScorecardError> {
    for c in s.chars() {
        if is_control_or_bidi(c) {
            let code = c as u32;
            let esc = format!("\\u{{{code:04X}}}");
            w.push_str(&esc)?;
        } else if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#' | '~' | '$' | '&'
        ) {
            w.push_char('\\')?;
            w.push_char(c)?;
        } else {
            w.push_char(c)?;
        }
    }
    Ok(())
}

/// Incremental byte-bounded string writer that checks capacity BEFORE every append.
struct BoundedWriter {
    buf: String,
    limit: usize,
}

impl BoundedWriter {
    fn new(limit: usize) -> Self {
        Self {
            buf: String::new(),
            limit,
        }
    }

    fn push_str(&mut self, s: &str) -> Result<(), ScorecardError> {
        let next_len = self
            .buf
            .len()
            .checked_add(s.len())
            .ok_or(ScorecardError::ReportTooLarge { limit: self.limit })?;
        if next_len > self.limit {
            return Err(ScorecardError::ReportTooLarge { limit: self.limit });
        }
        self.buf.push_str(s);
        Ok(())
    }

    fn push_char(&mut self, c: char) -> Result<(), ScorecardError> {
        let next_len = self
            .buf
            .len()
            .checked_add(c.len_utf8())
            .ok_or(ScorecardError::ReportTooLarge { limit: self.limit })?;
        if next_len > self.limit {
            return Err(ScorecardError::ReportTooLarge { limit: self.limit });
        }
        self.buf.push(c);
        Ok(())
    }

    fn into_string(self) -> String {
        self.buf
    }
}

/// Neumaier compensated floating-point accumulator for accurate log-space sums.
struct KahanSum {
    sum: f64,
    comp: f64,
}

impl KahanSum {
    fn new() -> Self {
        Self {
            sum: 0.0,
            comp: 0.0,
        }
    }

    fn add(&mut self, x: f64) {
        let t = self.sum + x;
        if self.sum.abs() >= x.abs() {
            self.comp += (self.sum - t) + x;
        } else {
            self.comp += (x - t) + self.sum;
        }
        self.sum = t;
    }

    fn total(&self) -> f64 {
        self.sum + self.comp
    }
}

/// Zero-dependency streaming FIPS 180-4 SHA-256 hasher.
struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    block_len: usize,
    total_bits: u64,
}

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
    fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            block: [0u8; 64],
            block_len: 0,
            total_bits: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) << 3);

        if self.block_len > 0 {
            let need = 64 - self.block_len;
            if data.len() < need {
                self.block[self.block_len..self.block_len + data.len()].copy_from_slice(data);
                self.block_len += data.len();
                return;
            }
            self.block[self.block_len..64].copy_from_slice(&data[..need]);
            let chunk = self.block;
            self.compress(&chunk);
            self.block_len = 0;
            data = &data[need..];
        }

        while data.len() >= 64 {
            let mut chunk = [0u8; 64];
            chunk.copy_from_slice(&data[..64]);
            self.compress(&chunk);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.block_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let total_bits = self.total_bits;
        self.block[self.block_len] = 0x80;
        self.block_len += 1;

        if self.block_len > 56 {
            self.block[self.block_len..64].fill(0);
            let chunk = self.block;
            self.compress(&chunk);
            self.block = [0u8; 64];
            self.block_len = 0;
        } else {
            self.block[self.block_len..56].fill(0);
        }

        self.block[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let chunk = self.block;
        self.compress(&chunk);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, chunk: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().enumerate().take(16) {
            let b = i * 4;
            *word = u32::from_be_bytes([chunk[b], chunk[b + 1], chunk[b + 2], chunk[b + 3]]);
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

fn to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task(id: &str) -> TaskScore {
        TaskScore {
            task_id: id.into(),
            trainable: true,
            try0_speedup: 1.10,
            best_of_8_speedup: 1.20,
            mean8_speedup: 1.15,
            baseline_speedup: 1.00,
            search_speedup: 1.18,
            judged: true,
        }
    }

    #[test]
    fn sha256_matches_nist_test_vectors() {
        let mut h = Sha256::new();
        h.update(b"");
        assert_eq!(
            to_lower_hex(&h.finalize()),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            to_lower_hex(&h.finalize()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut h = Sha256::new();
        h.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            to_lower_hex(&h.finalize()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );

        // Streaming across odd chunk boundaries
        let mut h = Sha256::new();
        let msg = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        for chunk in msg.chunks(7) {
            h.update(chunk);
        }
        assert_eq!(
            to_lower_hex(&h.finalize()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn verify_all_succeeds_and_matches_expected_counts() {
        let card = verify_all().expect("reference suite must verify");
        assert_eq!(card.total_tasks, 6);
        assert_eq!(card.trainable_tasks, 4);
        assert_eq!(card.unjudged_tasks, 0);
        assert_eq!(card.pass_at_1_count, 4);
        assert!((card.pass_at_1 - (4.0 / 6.0)).abs() < 1e-12);
        assert_eq!(card.faster_105, 5);
        assert_eq!(card.faster_115, 3);
        assert_eq!(
            card.h2h_vs_baseline,
            HeadToHead {
                wins: 5,
                losses: 0,
                ties: 1
            }
        );
        assert_eq!(
            card.h2h_vs_search,
            HeadToHead {
                wins: 3,
                losses: 2,
                ties: 1
            }
        );
        assert_eq!(card.h2h_vs_baseline.total(), 6);
        assert_eq!(card.h2h_vs_search.total(), 6);
        assert_eq!(card.receipt_sha256.len(), 64);
        assert!(card.geomean_trainable.is_some());
    }

    #[test]
    fn rejects_empty_suite() {
        let err = SealedScorecard::compute(&[], &[], DEFAULT_TIE_EPS).unwrap_err();
        assert_eq!(err, ScorecardError::EmptySuite);
    }

    #[test]
    fn rejects_duplicate_task_id() {
        let tasks = vec![sample_task("dup-1"), sample_task("dup-1")];
        let err = SealedScorecard::compute(&tasks, &[], DEFAULT_TIE_EPS).unwrap_err();
        assert_eq!(err, ScorecardError::DuplicateTaskId("dup-1".into()));
    }

    #[test]
    fn rejects_unjudged_tasks() {
        let mut t = sample_task("task-unjudged");
        t.judged = false;
        let err = SealedScorecard::compute(&[sample_task("task-ok"), t], &[], DEFAULT_TIE_EPS)
            .unwrap_err();
        assert_eq!(
            err,
            ScorecardError::UnjudgedTasks {
                count: 1,
                first_task_id: "task-unjudged".into(),
            }
        );
    }

    #[test]
    fn rejects_cross_split_contamination() {
        let tasks = vec![sample_task("leak-42")];
        let err =
            SealedScorecard::compute(&tasks, &["train-1", "leak-42"], DEFAULT_TIE_EPS).unwrap_err();
        assert_eq!(err, ScorecardError::ContaminatedTaskId("leak-42".into()));
    }

    #[test]
    fn rejects_invalid_task_ids() {
        let bad_ids = [
            "",
            "has space",
            "has\ttab",
            "has\nnewline",
            "ctrl\u{0007}bell",
            "del\u{007F}char",
            "c1\u{0085}nel",
            "ls\u{2028}sep",
            "ps\u{2029}sep",
            "bidi\u{202E}rlo",
            "bidi\u{2066}lri",
            "bom\u{FEFF}char",
            "train-gemm-small\u{200B}",
            "zwnj\u{200C}id",
            "zwj\u{200D}id",
            "wj\u{2060}id",
            "shy\u{00AD}id",
            "tag\u{E0001}id",
            "train-gemm-small\u{FE00}",
            "train-gemm-sm\u{0430}ll",
        ];
        for bad in bad_ids {
            let tasks = vec![sample_task(bad)];
            assert!(
                matches!(
                    SealedScorecard::compute(&tasks, &[], DEFAULT_TIE_EPS),
                    Err(ScorecardError::InvalidTaskId { .. })
                ),
                "expected InvalidTaskId for {bad:?}"
            );
        }

        let overlong = "a".repeat(MAX_TASK_ID_LEN + 1);
        let tasks = vec![sample_task(&overlong)];
        assert!(matches!(
            SealedScorecard::compute(&tasks, &[], DEFAULT_TIE_EPS),
            Err(ScorecardError::InvalidTaskId { .. })
        ));

        // Invalid train_task_ids entry is also rejected
        let ok = vec![sample_task("clean-task")];
        assert!(matches!(
            SealedScorecard::compute(&ok, &["bad train"], DEFAULT_TIE_EPS),
            Err(ScorecardError::InvalidTaskId { .. })
        ));
    }

    #[test]
    fn rejects_invalid_speedups_and_tie_eps() {
        for bad_eps in [-1e-12, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let tasks = vec![sample_task("t1")];
            assert!(matches!(
                SealedScorecard::compute(&tasks, &[], bad_eps),
                Err(ScorecardError::InvalidTieEps(_))
            ));
        }

        // -0.0 and +0.0 tie_eps are valid and produce identical receipt digests
        let c_pos = SealedScorecard::compute(&[sample_task("t1")], &[], 0.0).unwrap();
        let c_neg = SealedScorecard::compute(&[sample_task("t1")], &[], -0.0).unwrap();
        assert_eq!(c_pos.receipt_sha256, c_neg.receipt_sha256);

        let bad_vals = [0.0, -0.0, -1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        for &v in &bad_vals {
            for field_idx in 0..5 {
                let mut t = sample_task("t-bad");
                match field_idx {
                    0 => t.try0_speedup = v,
                    1 => t.best_of_8_speedup = v,
                    2 => t.mean8_speedup = v,
                    3 => t.baseline_speedup = v,
                    _ => t.search_speedup = v,
                }
                assert!(matches!(
                    SealedScorecard::compute(&[t], &[], DEFAULT_TIE_EPS),
                    Err(ScorecardError::InvalidSpeedup { .. })
                ));
            }
        }
    }

    #[test]
    fn handles_zero_trainable_tasks_cleanly() {
        let mut t = sample_task("eval-only-1");
        t.trainable = false;
        let card = SealedScorecard::compute(&[t], &[], DEFAULT_TIE_EPS).unwrap();
        assert_eq!(card.trainable_tasks, 0);
        assert_eq!(card.geomean_trainable, None);
        let json = card.render_json().unwrap();
        assert!(json.contains("\"geomean_trainable\": null"));
        let md = card.render_markdown().unwrap();
        assert!(md.contains("| `geomean_trainable` | n/a |"));
    }

    #[test]
    fn log_space_geomean_avoids_overflow_and_underflow() {
        let mut high = Vec::new();
        for i in 0..10 {
            let mut t = sample_task(&format!("hi-{i:02}"));
            t.best_of_8_speedup = 1e200;
            t.mean8_speedup = 1e200;
            high.push(t);
        }
        let card_hi = SealedScorecard::compute(&high, &[], DEFAULT_TIE_EPS).unwrap();
        assert!(card_hi.geomean_all.is_finite());
        assert!((card_hi.geomean_all / 1e200 - 1.0).abs() < 1e-12);

        let mut low = Vec::new();
        for i in 0..10 {
            let mut t = sample_task(&format!("lo-{i:02}"));
            t.best_of_8_speedup = 1e-200;
            t.mean8_speedup = 1e-200;
            low.push(t);
        }
        let card_lo = SealedScorecard::compute(&low, &[], DEFAULT_TIE_EPS).unwrap();
        assert!(card_lo.geomean_all.is_finite() && card_lo.geomean_all > 0.0);
        assert!((card_lo.geomean_all / 1e-200 - 1.0).abs() < 1e-12);

        // N = 47 tasks at f64::MAX must never overflow geomean to +inf or emit invalid JSON
        let mut max_tasks = Vec::new();
        for i in 0..47 {
            let mut t = sample_task(&format!("max-{i:02}"));
            t.best_of_8_speedup = f64::MAX;
            t.mean8_speedup = f64::MAX;
            max_tasks.push(t);
        }
        let card_max = SealedScorecard::compute(&max_tasks, &[], DEFAULT_TIE_EPS).unwrap();
        assert!(card_max.geomean_all.is_finite());
        assert!(card_max.geomean_trainable.unwrap().is_finite());
        assert!(card_max.mean8_gm.is_finite());
        let json_max = card_max.render_json().unwrap();
        assert!(!json_max.contains("inf"));
        assert!(!json_max.contains("NaN"));
        assert!(format_json_f64(f64::INFINITY).is_err());
        assert!(format_json_f64(f64::NAN).is_err());
    }

    #[test]
    fn json_preserves_full_f64_precision_and_markdown_includes_tie_eps() {
        let mut t1 = sample_task("prec-1");
        t1.best_of_8_speedup = 1.0000001;
        let mut t2 = sample_task("prec-1");
        t2.best_of_8_speedup = 1.0000002;
        let c1 = SealedScorecard::compute(&[t1], &[], DEFAULT_TIE_EPS).unwrap();
        let c2 = SealedScorecard::compute(&[t2], &[], DEFAULT_TIE_EPS).unwrap();
        assert_ne!(c1.receipt_sha256, c2.receipt_sha256);
        let j1 = c1.render_json().unwrap();
        let j2 = c2.render_json().unwrap();
        assert_ne!(j1, j2);
        assert!(j1.contains("1.0000001"));
        assert!(j2.contains("1.0000002"));

        let md = c1.render_markdown().unwrap();
        assert!(md.contains("| `tie_eps` |"));
    }

    #[test]
    fn h2h_respects_configurable_tie_eps() {
        let mut t = sample_task("tie-check");
        t.best_of_8_speedup = 1.0005;
        t.baseline_speedup = 1.0000;
        t.search_speedup = 1.0010;

        let tight = SealedScorecard::compute(&[t.clone()], &[], 1e-6).unwrap();
        assert_eq!(
            tight.h2h_vs_baseline,
            HeadToHead {
                wins: 1,
                losses: 0,
                ties: 0
            }
        );
        assert_eq!(
            tight.h2h_vs_search,
            HeadToHead {
                wins: 0,
                losses: 1,
                ties: 0
            }
        );

        let wide = SealedScorecard::compute(&[t], &[], 1e-3).unwrap();
        assert_eq!(
            wide.h2h_vs_baseline,
            HeadToHead {
                wins: 0,
                losses: 0,
                ties: 1
            }
        );
        assert_eq!(
            wide.h2h_vs_search,
            HeadToHead {
                wins: 0,
                losses: 0,
                ties: 1
            }
        );
    }

    #[test]
    fn escapes_hostile_json_and_markdown_characters() {
        let hostile = "a\"b\\c\u{0000}\u{0008}\u{000C}\n\r\t\u{007F}\u{0080}\u{009F}\u{200B}\u{2028}\u{2029}\u{202E}\u{2066}\u{FEFF}\u{E0001}|*`<>[]&";
        let j = escape_json_str(hostile, 1024).unwrap();
        assert!(j.contains("\\\""));
        assert!(j.contains("\\\\"));
        assert!(j.contains("\\u0000"));
        assert!(j.contains("\\b"));
        assert!(j.contains("\\f"));
        assert!(j.contains("\\n"));
        assert!(j.contains("\\r"));
        assert!(j.contains("\\t"));
        assert!(j.contains("\\u007f"));
        assert!(j.contains("\\u0080"));
        assert!(j.contains("\\u009f"));
        assert!(j.contains("\\u200b"));
        assert!(j.contains("\\u2028"));
        assert!(j.contains("\\u2029"));
        assert!(j.contains("\\u202e"));
        assert!(j.contains("\\u2066"));
        assert!(j.contains("\\ufeff"));
        assert!(j.contains("\\udb40\\udc01"));
        assert!(!j.chars().any(is_control_or_bidi));

        let m = escape_markdown_str(hostile, 1024).unwrap();
        assert!(m.contains("\\u{0000}"));
        assert!(m.contains("\\u{007F}"));
        assert!(m.contains("\\u{009F}"));
        assert!(m.contains("\\u{200B}"));
        assert!(m.contains("\\u{2028}"));
        assert!(m.contains("\\u{2029}"));
        assert!(m.contains("\\u{202E}"));
        assert!(m.contains("\\u{2066}"));
        assert!(m.contains("\\u{E0001}"));
        assert!(m.contains("\\|"));
        assert!(m.contains("\\*"));
        assert!(m.contains("\\`"));
        assert!(m.contains("\\&"));
        assert!(!m.chars().any(is_control_or_bidi));
    }

    #[test]
    fn enforces_incremental_report_byte_cap() {
        let card = verify_all().unwrap();
        let json = card.render_json().unwrap();
        let md = card.render_markdown().unwrap();

        // Exact fit succeeds; 1 byte below fails cleanly.
        assert_eq!(card.render_json_with_limit(json.len()).unwrap(), json);
        assert_eq!(
            card.render_json_with_limit(json.len() - 1).unwrap_err(),
            ScorecardError::ReportTooLarge {
                limit: json.len() - 1
            }
        );

        assert_eq!(card.render_markdown_with_limit(md.len()).unwrap(), md);
        assert_eq!(
            card.render_markdown_with_limit(md.len() - 1).unwrap_err(),
            ScorecardError::ReportTooLarge {
                limit: md.len() - 1
            }
        );

        // Escaper also respects tight limit before appending
        assert_eq!(
            escape_json_str("abcdef", 3).unwrap_err(),
            ScorecardError::ReportTooLarge { limit: 3 }
        );
    }
}
