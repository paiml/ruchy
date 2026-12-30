use core::fmt;

/// Errors produced while parsing or validating structured chain-of-thought
/// turns, rewrite actions, target profiles, and trajectories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CotError {
    /// Input contains a disallowed control character.
    ControlChar { byte_offset: usize, code: u32 },
    /// Target profile name is not one of the supported profiles.
    UnknownTargetProfile(String),
    /// Malformed `[TARGET <profile>]` header syntax.
    MalformedTargetHeader(String),
    /// Duplicate `[TARGET ...]` header in a single turn.
    DuplicateTargetHeader,
    /// Duplicate `<bottleneck>` section in a single turn.
    DuplicateBottleneck,
    /// Malformed or unclosed XML-like section tag.
    MalformedTag(String),
    /// Required `<thought>` section is missing.
    MissingThought,
    /// `<thought>` section is empty or whitespace-only.
    EmptyThought,
    /// `<thought>` section exceeds the configured byte budget.
    ThoughtTooLarge { len: usize, max: usize },
    /// `<bottleneck>` section is empty, multi-line, or invalid.
    InvalidBottleneck(String),
    /// Required `<action>` section is missing.
    MissingAction,
    /// `<action>` section is empty or whitespace-only.
    EmptyAction,
    /// Unexpected non-whitespace content before, between, or after sections.
    TrailingGarbage(String),
    /// Action verb is unknown or has the wrong number of arguments.
    InvalidActionSyntax(String),
    /// Function, callee, or kernel identifier failed syntax validation.
    InvalidIdentifier { field: &'static str, value: String },
    /// Loop index could not be parsed as a canonical non-negative integer.
    InvalidLoopIndex(String),
    /// `jam` factor must be a power of two in `2..=64`.
    InvalidJamFactor(String),
    /// `fuse` requires two distinct loop indices (`loop_a != loop_b`).
    SelfFuse { fn_name: String, loop_idx: usize },
    /// Trajectory contains zero turns.
    EmptyTrajectory,
    /// Trajectory exceeds the configured step budget.
    StepBudgetExceeded { steps: usize, max_steps: usize },
    /// Trajectory does not terminate with `RewriteAction::Done`.
    MissingDoneTermination,
    /// A turn appears after `RewriteAction::Done`.
    ActionAfterDone { step: usize },
    /// Two consecutive turns emit the same rewrite action.
    DuplicateConsecutiveAction { step: usize, action: String },
    /// Turns within one trajectory declare conflicting target profiles.
    TargetMismatch { expected: String, found: String },
}

impl fmt::Display for CotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ControlChar { byte_offset, code } => {
                write!(
                    f,
                    "disallowed control character U+{code:04X} at byte offset {byte_offset}"
                )
            }
            Self::UnknownTargetProfile(s) => write!(f, "unknown target profile: {s:?}"),
            Self::MalformedTargetHeader(s) => write!(f, "malformed target header: {s:?}"),
            Self::DuplicateTargetHeader => write!(f, "duplicate [TARGET ...] header"),
            Self::DuplicateBottleneck => write!(f, "duplicate <bottleneck> section"),
            Self::MalformedTag(msg) => write!(f, "malformed section tag: {msg}"),
            Self::MissingThought => write!(f, "missing <thought> section"),
            Self::EmptyThought => write!(f, "<thought> section must not be empty"),
            Self::ThoughtTooLarge { len, max } => {
                write!(f, "<thought> length {len} exceeds max_thought_bytes {max}")
            }
            Self::InvalidBottleneck(msg) => write!(f, "invalid <bottleneck>: {msg}"),
            Self::MissingAction => write!(f, "missing <action> section"),
            Self::EmptyAction => write!(f, "<action> section must not be empty"),
            Self::TrailingGarbage(s) => write!(f, "unexpected content outside tags: {s:?}"),
            Self::InvalidActionSyntax(s) => write!(f, "invalid rewrite action syntax: {s:?}"),
            Self::InvalidIdentifier { field, value } => {
                write!(f, "invalid {field} identifier: {value:?}")
            }
            Self::InvalidLoopIndex(s) => write!(f, "invalid loop index: {s:?}"),
            Self::InvalidJamFactor(s) => {
                write!(
                    f,
                    "invalid jam factor {s:?}: must be power of two in 2..=64"
                )
            }
            Self::SelfFuse { fn_name, loop_idx } => {
                write!(f, "cannot self-fuse {fn_name} loop {loop_idx} with itself")
            }
            Self::EmptyTrajectory => write!(f, "trajectory must contain at least one turn"),
            Self::StepBudgetExceeded { steps, max_steps } => {
                write!(
                    f,
                    "trajectory has {steps} steps, exceeding max_steps {max_steps}"
                )
            }
            Self::MissingDoneTermination => {
                write!(f, "trajectory must terminate with `done`")
            }
            Self::ActionAfterDone { step } => {
                write!(f, "action at step {step} appears after `done`")
            }
            Self::DuplicateConsecutiveAction { step, action } => {
                write!(f, "duplicate consecutive action at step {step}: {action}")
            }
            Self::TargetMismatch { expected, found } => {
                write!(
                    f,
                    "conflicting target profile in trajectory: expected {expected}, found {found}"
                )
            }
        }
    }
}

impl std::error::Error for CotError {}
