//! Typed errors for the fresh unseen 5-target sealed benchmark harness.

use std::fmt;

/// Error returned by suite validation, contamination checking, or scoring.
#[derive(Debug, Clone, PartialEq)]
pub enum BenchError {
    /// Suite contains zero tasks.
    EmptySuite,
    /// Duplicate task identifier detected.
    DuplicateTaskId(String),
    /// Task identifier is empty or contains non-slug characters.
    InvalidTaskId(String),
    /// Required task field is empty.
    EmptyField {
        task_id: String,
        field: &'static str,
    },
    /// Task field exceeds configured safety cap.
    SizeCapExceeded {
        task_id: String,
        field: &'static str,
        len: usize,
        max: usize,
    },
    /// Target coverage does not match expected balanced count per target.
    UnbalancedTargets {
        target: &'static str,
        got: usize,
        expected: usize,
    },
    /// Corpus byte total exceeds `MAX_CORPUS_BYTES`.
    CorpusTooLarge { total: usize, max: usize },
    /// Cumulative sealed task text bytes exceed `MAX_TASK_TEXT_BYTES`.
    TaskTextTooLarge { total: usize, max: usize },
    /// Number of tasks exceeds `MAX_TASKS`.
    TooManyTasks { count: usize, max: usize },
    /// Number of corpus documents exceeds `MAX_CORPUS_DOCS`.
    TooManyCorpusDocs { count: usize, max: usize },
    /// Overlap threshold is outside `[0.0, 1.0]` or non-finite.
    InvalidThreshold(f64),
    /// Invalid `pass@k` domain (`k == 0`, `n < k`, or `c > n`).
    InvalidPassAtK { n: usize, c: usize, k: usize },
    /// Trial references a task ID not present in the suite.
    UnknownTaskId(String),
    /// Trial target does not match the suite task's target.
    TargetMismatch {
        task_id: String,
        expected: &'static str,
        got: &'static str,
    },
    /// Task has fewer than `k` recorded trials.
    InsufficientTrials {
        task_id: String,
        got: usize,
        required: usize,
    },
}

impl fmt::Display for BenchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySuite => write!(f, "sealed benchmark suite is empty"),
            Self::DuplicateTaskId(id) => write!(f, "duplicate task id `{id}`"),
            Self::InvalidTaskId(id) => write!(f, "invalid ASCII slug task id `{id}`"),
            Self::EmptyField { task_id, field } => {
                write!(f, "task `{task_id}` has empty `{field}`")
            }
            Self::SizeCapExceeded {
                task_id,
                field,
                len,
                max,
            } => write!(
                f,
                "task `{task_id}` field `{field}` ({len}) exceeds max {max}"
            ),
            Self::UnbalancedTargets {
                target,
                got,
                expected,
            } => write!(f, "target `{target}` has {got} tasks, expected {expected}"),
            Self::CorpusTooLarge { total, max } => {
                write!(f, "corpus size {total} bytes exceeds cap {max}")
            }
            Self::TaskTextTooLarge { total, max } => {
                write!(f, "task text size {total} bytes exceeds cap {max}")
            }
            Self::TooManyTasks { count, max } => {
                write!(f, "task count {count} exceeds cap {max}")
            }
            Self::TooManyCorpusDocs { count, max } => {
                write!(f, "corpus document count {count} exceeds cap {max}")
            }
            Self::InvalidThreshold(t) => {
                write!(
                    f,
                    "invalid n-gram Jaccard threshold {t} (expected 0.0..=1.0)"
                )
            }
            Self::InvalidPassAtK { n, c, k } => {
                write!(f, "invalid pass@k domain: n={n}, c={c}, k={k}")
            }
            Self::UnknownTaskId(id) => write!(f, "trial references unknown task `{id}`"),
            Self::TargetMismatch {
                task_id,
                expected,
                got,
            } => write!(
                f,
                "task `{task_id}` target mismatch: expected `{expected}`, got `{got}`"
            ),
            Self::InsufficientTrials {
                task_id,
                got,
                required,
            } => write!(
                f,
                "task `{task_id}` has {got} trial(s), need at least {required}"
            ),
        }
    }
}

impl std::error::Error for BenchError {}
