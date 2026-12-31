//! Schema-enforced structured-CoT self-play pipeline.
//!
//! Implements the four-slot structured chain-of-thought schema, linear-time
//! anti-contamination sealed-split gate, deterministic 80/20 on-policy plus
//! hard-margin SFT mixture builder, and strict RFC 8259 JSONL renderer with
//! zero third-party dependencies and zero `unsafe` code.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Maximum UTF-8 byte length permitted for a single string field.
pub const MAX_FIELD_BYTES: usize = 4096;

/// Maximum UTF-8 byte length permitted for a `task_id` field.
pub const MAX_TASK_ID_BYTES: usize = 128;

/// Maximum number of normalized tokens permitted in a single prompt.
pub const MAX_PROMPT_TOKENS: usize = 2048;

/// Contiguous token window length for n-gram contamination checks.
pub const NGRAM_WINDOW: usize = 5;

/// Maximum UTF-8 byte length permitted for a single rendered JSONL record.
pub const MAX_RECORD_BYTES: usize = 16 * 1024;

/// Maximum UTF-8 byte length permitted for an entire rendered JSONL dataset.
pub const MAX_DATASET_BYTES: usize = 4 * 1024 * 1024;

/// Default on-policy percentage for the 80/20 SFT mixture.
pub const DEFAULT_ON_POLICY_PCT: u8 = 80;

/// Default hard-margin percentage for the 80/20 SFT mixture.
pub const DEFAULT_HARD_MARGIN_PCT: u8 = 20;

/// Target lowering backend for a structured-CoT self-play rollout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LowerTarget {
    /// Safe Rust lowering target.
    Rust,
    /// NVIDIA PTX GPU kernel lowering target.
    Ptx,
    /// Native assembly lowering target.
    Asm,
    /// Rattle intermediate representation lowering target.
    Rattle,
    /// Lean proof lowering target.
    Lean,
}

impl LowerTarget {
    /// Returns the canonical lowercase JSON label for this target.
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

/// A verified structured-CoT self-play rollout with the four mandatory slots.
#[derive(Debug, Clone, PartialEq)]
pub struct CotRollout {
    /// Unique identifier for the task.
    pub task_id: String,
    /// Task prompt text.
    pub prompt: String,
    /// Lowering backend targeted by the rollout.
    pub target: LowerTarget,
    /// Slot 1: diagnosed bottleneck in the baseline program or proof.
    pub bottleneck: String,
    /// Slot 2: memory stride, data reuse, or structural reuse pattern.
    pub stride_or_reuse: String,
    /// Slot 3: causal rationale connecting the bottleneck to the step.
    pub why_step: String,
    /// Slot 4: concrete transformation or proof step applied.
    pub step: String,
    /// Measured speedup ratio relative to baseline (must be finite and `> 0.0`).
    pub speedup_ratio: f64,
    /// Whether the rollout passed equivalence and verifier checks.
    pub verified: bool,
    /// Whether the rollout belongs to the hard-margin SFT pool.
    pub hard_margin: bool,
}

/// A held-out evaluation task in the sealed split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedTask {
    /// Unique identifier for the sealed task.
    pub task_id: String,
    /// Sealed task prompt text.
    pub prompt: String,
}

/// Configuration for deterministic on-policy plus hard-margin SFT mixture selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixtureConfig {
    /// Total number of rollouts to select for the mixture.
    pub total_samples: usize,
    /// Percentage of samples drawn from the on-policy (`!hard_margin`) pool.
    pub on_policy_pct: u8,
    /// Percentage of samples drawn from the hard-margin (`hard_margin`) pool.
    pub hard_margin_pct: u8,
}

impl MixtureConfig {
    /// Creates the default 80/20 on-policy + hard-margin mixture configuration.
    #[must_use]
    pub const fn default_80_20(total_samples: usize) -> Self {
        Self {
            total_samples,
            on_policy_pct: DEFAULT_ON_POLICY_PCT,
            hard_margin_pct: DEFAULT_HARD_MARGIN_PCT,
        }
    }

    /// Validates the mixture configuration and returns `(on_policy_count, hard_margin_count)`.
    ///
    /// # Errors
    ///
    /// Returns [`PipelineError::InvalidMixtureConfig`] if `total_samples == 0`,
    /// if either percentage is `0`, if `on_policy_pct + hard_margin_pct != 100`,
    /// or if the requested percentages do not yield exact integer sample counts.
    pub fn validate(self) -> Result<(usize, usize), PipelineError> {
        if self.total_samples == 0 {
            return Err(PipelineError::InvalidMixtureConfig {
                reason: "total_samples must be greater than zero",
            });
        }
        if self.on_policy_pct == 0 || self.hard_margin_pct == 0 {
            return Err(PipelineError::InvalidMixtureConfig {
                reason: "both on_policy_pct and hard_margin_pct must be non-zero",
            });
        }
        if u16::from(self.on_policy_pct) + u16::from(self.hard_margin_pct) != 100 {
            return Err(PipelineError::InvalidMixtureConfig {
                reason: "on_policy_pct + hard_margin_pct must equal 100",
            });
        }
        let Some(on_num) = self
            .total_samples
            .checked_mul(usize::from(self.on_policy_pct))
        else {
            return Err(PipelineError::InvalidMixtureConfig {
                reason: "total_samples overflowed ratio calculation",
            });
        };
        if on_num % 100 != 0 {
            return Err(PipelineError::InvalidMixtureConfig {
                reason: "total_samples does not divide cleanly by the requested ratio",
            });
        }
        let on_policy_count = on_num / 100;
        let hard_margin_count = self.total_samples - on_policy_count;
        if on_policy_count == 0 || hard_margin_count == 0 {
            return Err(PipelineError::InvalidMixtureConfig {
                reason: "both mixture pools must receive at least one sample",
            });
        }
        Ok((on_policy_count, hard_margin_count))
    }
}

/// Errors returned by schema validation, contamination gating, mixture building, and export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    /// A required string field was empty.
    EmptyField {
        /// Name of the empty field.
        field: &'static str,
    },
    /// A required string field contained only whitespace.
    WhitespaceOnlyField {
        /// Name of the whitespace-only field.
        field: &'static str,
    },
    /// A `task_id` contained disallowed whitespace or syntax.
    InvalidTaskId {
        /// Explanation of why `task_id` was rejected.
        reason: &'static str,
    },
    /// A string field contained a forbidden control, Bidi, or invisible character.
    ForbiddenCharacter {
        /// Name of the offending field.
        field: &'static str,
        /// Unicode scalar value (`u32`) of the forbidden character.
        codepoint: u32,
    },
    /// A string field exceeded its byte-length cap.
    FieldTooLarge {
        /// Name of the oversized field.
        field: &'static str,
        /// Actual UTF-8 byte length.
        bytes: usize,
        /// Maximum allowed UTF-8 byte length.
        max_bytes: usize,
    },
    /// A prompt exceeded [`MAX_PROMPT_TOKENS`] normalized tokens.
    TooManyPromptTokens {
        /// Name of the prompt field.
        field: &'static str,
        /// Token count observed.
        tokens: usize,
        /// Maximum token count permitted.
        max_tokens: usize,
    },
    /// A prompt contained no alphanumeric tokens after normalization.
    EmptyNormalizedPrompt {
        /// Name of the prompt field.
        field: &'static str,
    },
    /// `speedup_ratio` was non-finite (`NaN`/`Inf`) or `<= 0.0`.
    InvalidSpeedupRatio {
        /// IEEE-754 bit pattern of the invalid `f64`.
        bits: u64,
    },
    /// A rollout had `verified == false` and cannot enter an SFT dataset.
    UnverifiedRollout {
        /// Identifier of the unverified rollout.
        task_id: String,
    },
    /// The training split was empty (anti-vacuity violation).
    EmptyTrainSplit,
    /// The sealed evaluation split was empty (anti-vacuity violation).
    EmptySealedSplit,
    /// A training rollout shared a `task_id` with a sealed task.
    LeakageTaskId {
        /// Overlapping `task_id`.
        task_id: String,
    },
    /// A training prompt matched a sealed prompt's normalized SHA-256 digest.
    LeakagePromptHash {
        /// Identifier of the training rollout.
        train_task_id: String,
        /// Identifier of the matched sealed task.
        sealed_task_id: String,
    },
    /// A training prompt shared a `>= 5`-token normalized n-gram with a sealed task.
    LeakageNgramOverlap {
        /// Identifier of the training rollout.
        train_task_id: String,
        /// Identifier of the matched sealed task.
        sealed_task_id: String,
        /// Overlapping normalized n-gram.
        ngram: String,
    },
    /// A short (`< 5`-token) training prompt matched a sealed prompt exactly after normalization.
    LeakageShortPromptExact {
        /// Identifier of the training rollout.
        train_task_id: String,
        /// Identifier of the matched sealed task.
        sealed_task_id: String,
    },
    /// The mixture ratio or sample count configuration was invalid.
    InvalidMixtureConfig {
        /// Reason the configuration was rejected.
        reason: &'static str,
    },
    /// A mixture pool did not have enough verified candidates.
    InsufficientPool {
        /// Pool name (`"on_policy"` or `"hard_margin"`).
        pool: &'static str,
        /// Number of candidates required.
        required: usize,
        /// Number of candidates available.
        available: usize,
    },
    /// A single rendered JSONL record exceeded the record byte cap.
    RecordTooLarge {
        /// Identifier of the offending rollout.
        task_id: String,
        /// Attempted byte length.
        bytes: usize,
        /// Maximum allowed byte length.
        max_bytes: usize,
    },
    /// The rendered JSONL dataset exceeded the dataset byte cap.
    DatasetTooLarge {
        /// Attempted total byte length.
        bytes: usize,
        /// Maximum allowed total byte length.
        max_bytes: usize,
    },
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField { field } => write!(f, "field `{field}` must not be empty"),
            Self::WhitespaceOnlyField { field } => {
                write!(f, "field `{field}` must not be whitespace-only")
            }
            Self::InvalidTaskId { reason } => write!(f, "invalid task_id: {reason}"),
            Self::ForbiddenCharacter { field, codepoint } => {
                write!(
                    f,
                    "field `{field}` contains forbidden character U+{codepoint:04X}"
                )
            }
            Self::FieldTooLarge {
                field,
                bytes,
                max_bytes,
            } => write!(
                f,
                "field `{field}` is {bytes} bytes, exceeding cap of {max_bytes} bytes"
            ),
            Self::TooManyPromptTokens {
                field,
                tokens,
                max_tokens,
            } => write!(
                f,
                "field `{field}` has {tokens} normalized tokens, exceeding cap of {max_tokens}"
            ),
            Self::EmptyNormalizedPrompt { field } => {
                write!(f, "field `{field}` has no alphanumeric tokens")
            }
            Self::InvalidSpeedupRatio { bits } => {
                let val = f64::from_bits(*bits);
                write!(
                    f,
                    "speedup_ratio must be finite and strictly positive, got {val}"
                )
            }
            Self::UnverifiedRollout { task_id } => {
                write!(
                    f,
                    "unverified rollout `{task_id}` is forbidden in SFT datasets"
                )
            }
            Self::EmptyTrainSplit => write!(f, "training split must not be empty"),
            Self::EmptySealedSplit => write!(f, "sealed split must not be empty"),
            Self::LeakageTaskId { task_id } => {
                write!(f, "sealed-split leakage: shared task_id `{task_id}`")
            }
            Self::LeakagePromptHash {
                train_task_id,
                sealed_task_id,
            } => write!(
                f,
                "sealed-split leakage: train `{train_task_id}` matches sealed `{sealed_task_id}` normalized prompt hash"
            ),
            Self::LeakageNgramOverlap {
                train_task_id,
                sealed_task_id,
                ngram,
            } => write!(
                f,
                "sealed-split leakage: train `{train_task_id}` shares {NGRAM_WINDOW}-gram `{ngram}` with sealed `{sealed_task_id}`"
            ),
            Self::LeakageShortPromptExact {
                train_task_id,
                sealed_task_id,
            } => write!(
                f,
                "sealed-split leakage: short train prompt `{train_task_id}` exactly matches sealed `{sealed_task_id}`"
            ),
            Self::InvalidMixtureConfig { reason } => {
                write!(f, "invalid mixture configuration: {reason}")
            }
            Self::InsufficientPool {
                pool,
                required,
                available,
            } => write!(
                f,
                "insufficient `{pool}` pool: required {required}, available {available}"
            ),
            Self::RecordTooLarge {
                task_id,
                bytes,
                max_bytes,
            } => write!(
                f,
                "rendered record for `{task_id}` requires {bytes} bytes, exceeding cap of {max_bytes}"
            ),
            Self::DatasetTooLarge { bytes, max_bytes } => {
                write!(
                    f,
                    "rendered dataset requires {bytes} bytes, exceeding cap of {max_bytes}"
                )
            }
        }
    }
}

impl std::error::Error for PipelineError {}

/// Returns `true` if `ch` is a C0/DEL/C1 control, LS/PS, Bidi override, or invisible/default-ignorable char.
#[must_use]
pub const fn is_forbidden_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0000..=0x001F // C0 controls (NUL, TAB, LF, CR, etc.)
        | 0x007F..=0x009F // DEL and C1 controls
        | 0x00AD // soft hyphen
        | 0x034F // combining grapheme joiner
        | 0x061C // Arabic letter mark (Bidi)
        | 0x115F..=0x1160 // Hangul fillers
        | 0x17B4..=0x17B5 // Khmer invisible inherent vowels
        | 0x180B..=0x180F // Mongolian variation selectors & vowel separator
        | 0x200B..=0x200F // ZWSP, ZWNJ, ZWJ, LRM, RLM
        | 0x2028..=0x202E // LS, PS, LRE, RLE, PDF, LRO, RLO
        | 0x2060..=0x206F // word joiner, invisible ops, Bidi isolates, deprecated format controls
        | 0x3164 // Hangul filler
        | 0xFE00..=0xFE0F // Variation Selectors
        | 0xFEFF // BOM / ZWNBSP
        | 0xFFA0 // Halfwidth Hangul filler
        | 0xFFF0..=0xFFFB // interlinear annotation controls
        | 0x1BCA0..=0x1BCA3 // Shorthand format controls
        | 0x1D173..=0x1D17A // Musical symbol format controls
        | 0xE0000..=0xE0FFF // Plane 14 Default_Ignorable_Code_Point (tags, variation selectors, reserved)
    )
}

/// Returns `true` if `ch` must be `\uXXXX`-escaped in strict RFC 8259 JSON strings.
const fn must_escape_json_codepoint(ch: char) -> bool {
    let cp = ch as u32;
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

fn validate_text_field(
    field: &'static str,
    value: &str,
    max_bytes: usize,
) -> Result<(), PipelineError> {
    if value.is_empty() {
        return Err(PipelineError::EmptyField { field });
    }
    if value.len() > max_bytes {
        return Err(PipelineError::FieldTooLarge {
            field,
            bytes: value.len(),
            max_bytes,
        });
    }
    for ch in value.chars() {
        if is_forbidden_char(ch) {
            return Err(PipelineError::ForbiddenCharacter {
                field,
                codepoint: ch as u32,
            });
        }
    }
    if value.trim().is_empty() {
        return Err(PipelineError::WhitespaceOnlyField { field });
    }
    Ok(())
}

fn validate_task_id(task_id: &str) -> Result<(), PipelineError> {
    validate_text_field("task_id", task_id, MAX_TASK_ID_BYTES)?;
    if task_id.chars().any(char::is_whitespace) {
        return Err(PipelineError::InvalidTaskId {
            reason: "task_id must not contain whitespace",
        });
    }
    Ok(())
}

fn normalize_prompt_tokens(
    field: &'static str,
    prompt: &str,
) -> Result<Vec<String>, PipelineError> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for raw_ch in prompt.chars().flat_map(char::to_lowercase) {
        let ch = if raw_ch == '\u{03C2}' {
            '\u{03C3}'
        } else {
            raw_ch
        };
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
            if tokens.len() > MAX_PROMPT_TOKENS {
                return Err(PipelineError::TooManyPromptTokens {
                    field,
                    tokens: tokens.len(),
                    max_tokens: MAX_PROMPT_TOKENS,
                });
            }
        }
    }
    if !current.is_empty() {
        tokens.push(current);
        if tokens.len() > MAX_PROMPT_TOKENS {
            return Err(PipelineError::TooManyPromptTokens {
                field,
                tokens: tokens.len(),
                max_tokens: MAX_PROMPT_TOKENS,
            });
        }
    }
    if tokens.is_empty() {
        return Err(PipelineError::EmptyNormalizedPrompt { field });
    }
    Ok(tokens)
}

impl CotRollout {
    /// Validates all required fields, character invariants, speedup ratio, and verification flag.
    ///
    /// # Errors
    ///
    /// Returns a [`PipelineError`] if any required slot is empty, whitespace-only,
    /// oversized, or contains forbidden characters; if `speedup_ratio` is non-finite
    /// or `<= 0.0`; if `prompt` cannot be normalized within token limits; or if
    /// `verified` is `false`.
    pub fn validate(&self) -> Result<(), PipelineError> {
        validate_task_id(&self.task_id)?;
        validate_text_field("prompt", &self.prompt, MAX_FIELD_BYTES)?;
        let _ = normalize_prompt_tokens("prompt", &self.prompt)?;
        validate_text_field("bottleneck", &self.bottleneck, MAX_FIELD_BYTES)?;
        validate_text_field("stride_or_reuse", &self.stride_or_reuse, MAX_FIELD_BYTES)?;
        validate_text_field("why_step", &self.why_step, MAX_FIELD_BYTES)?;
        validate_text_field("step", &self.step, MAX_FIELD_BYTES)?;
        if !self.speedup_ratio.is_finite() || self.speedup_ratio <= 0.0 {
            return Err(PipelineError::InvalidSpeedupRatio {
                bits: self.speedup_ratio.to_bits(),
            });
        }
        if !self.verified {
            return Err(PipelineError::UnverifiedRollout {
                task_id: self.task_id.clone(),
            });
        }
        Ok(())
    }
}

impl SealedTask {
    /// Validates the sealed task's identifier and prompt.
    ///
    /// # Errors
    ///
    /// Returns a [`PipelineError`] if `task_id` or `prompt` violates field or token bounds.
    pub fn validate(&self) -> Result<(), PipelineError> {
        validate_task_id(&self.task_id)?;
        validate_text_field("prompt", &self.prompt, MAX_FIELD_BYTES)?;
        let _ = normalize_prompt_tokens("prompt", &self.prompt)?;
        Ok(())
    }
}

struct SealedIndex<'a> {
    ids: HashSet<&'a str>,
    prompt_hashes: HashMap<[u8; 32], &'a str>,
    short_exact: HashMap<String, &'a str>,
    ngrams: HashMap<String, &'a str>,
}

fn index_sealed_tasks(sealed: &[SealedTask]) -> Result<SealedIndex<'_>, PipelineError> {
    let mut index = SealedIndex {
        ids: HashSet::with_capacity(sealed.len()),
        prompt_hashes: HashMap::with_capacity(sealed.len()),
        short_exact: HashMap::new(),
        ngrams: HashMap::new(),
    };
    for task in sealed {
        task.validate()?;
        let tokens = normalize_prompt_tokens("prompt", &task.prompt)?;
        let canonical = tokens.join(" ");
        let digest = sha256(canonical.as_bytes());
        index.ids.insert(task.task_id.as_str());
        index
            .prompt_hashes
            .entry(digest)
            .or_insert(task.task_id.as_str());
        if tokens.len() < NGRAM_WINDOW {
            index
                .short_exact
                .entry(canonical)
                .or_insert(task.task_id.as_str());
        } else {
            for window in tokens.windows(NGRAM_WINDOW) {
                index
                    .ngrams
                    .entry(window.join(" "))
                    .or_insert(task.task_id.as_str());
            }
        }
    }
    Ok(index)
}

fn check_rollout_leakage(
    rollout: &CotRollout,
    index: &SealedIndex<'_>,
) -> Result<(), PipelineError> {
    rollout.validate()?;
    if index.ids.contains(rollout.task_id.as_str()) {
        return Err(PipelineError::LeakageTaskId {
            task_id: rollout.task_id.clone(),
        });
    }
    let tokens = normalize_prompt_tokens("prompt", &rollout.prompt)?;
    let canonical = tokens.join(" ");
    if tokens.len() < NGRAM_WINDOW {
        if let Some(&sealed_id) = index.short_exact.get(&canonical) {
            return Err(PipelineError::LeakageShortPromptExact {
                train_task_id: rollout.task_id.clone(),
                sealed_task_id: sealed_id.to_owned(),
            });
        }
    }
    let digest = sha256(canonical.as_bytes());
    if let Some(&sealed_id) = index.prompt_hashes.get(&digest) {
        return Err(PipelineError::LeakagePromptHash {
            train_task_id: rollout.task_id.clone(),
            sealed_task_id: sealed_id.to_owned(),
        });
    }
    for window in tokens.windows(NGRAM_WINDOW) {
        let ngram = window.join(" ");
        if let Some(&sealed_id) = index.ngrams.get(&ngram) {
            return Err(PipelineError::LeakageNgramOverlap {
                train_task_id: rollout.task_id.clone(),
                sealed_task_id: sealed_id.to_owned(),
                ngram,
            });
        }
    }
    Ok(())
}

/// Checks that `train` has zero contamination against `sealed`.
///
/// Enforces:
/// 1. Anti-vacuity: both `train` and `sealed` must be non-empty.
/// 2. Schema validity of every training rollout and sealed task.
/// 3. Zero shared `task_id`s.
/// 4. Zero `< 5`-token exact normalized prompt matches.
/// 5. Zero normalized prompt SHA-256 hash matches.
/// 6. Zero `>= 5`-token normalized n-gram overlaps.
///
/// All sealed indices are pre-built once in hash tables so runtime is strictly
/// linear in total token count (no quadratic rescans).
///
/// # Errors
///
/// Returns a [`PipelineError`] on empty splits, invalid records, or any detected leakage.
pub fn check_sealed_split(
    train: &[CotRollout],
    sealed: &[SealedTask],
) -> Result<(), PipelineError> {
    if train.is_empty() {
        return Err(PipelineError::EmptyTrainSplit);
    }
    if sealed.is_empty() {
        return Err(PipelineError::EmptySealedSplit);
    }
    let index = index_sealed_tasks(sealed)?;
    for rollout in train {
        check_rollout_leakage(rollout, &index)?;
    }
    Ok(())
}

fn deterministic_rollout_cmp(a: &CotRollout, b: &CotRollout) -> Ordering {
    b.speedup_ratio
        .total_cmp(&a.speedup_ratio)
        .then_with(|| a.task_id.cmp(&b.task_id))
        .then_with(|| a.target.cmp(&b.target))
        .then_with(|| a.bottleneck.cmp(&b.bottleneck))
        .then_with(|| a.stride_or_reuse.cmp(&b.stride_or_reuse))
        .then_with(|| a.why_step.cmp(&b.why_step))
        .then_with(|| a.step.cmp(&b.step))
        .then_with(|| a.prompt.cmp(&b.prompt))
}

/// Builds a deterministic on-policy plus hard-margin SFT mixture (default 80/20).
///
/// All candidates are validated before partitioning. Within each pool, rollouts
/// are ranked deterministically by descending `speedup_ratio` with total
/// lexicographic tie-breaking so output is invariant to input ordering.
///
/// # Errors
///
/// Returns a [`PipelineError`] if `config` is invalid, if any candidate fails
/// [`CotRollout::validate`], or if either pool lacks enough verified candidates.
pub fn build_sft_mixture(
    candidates: &[CotRollout],
    config: MixtureConfig,
) -> Result<Vec<CotRollout>, PipelineError> {
    let (on_policy_needed, hard_margin_needed) = config.validate()?;

    let mut on_policy: Vec<&CotRollout> = Vec::new();
    let mut hard_margin: Vec<&CotRollout> = Vec::new();

    for rollout in candidates {
        rollout.validate()?;
        if rollout.hard_margin {
            hard_margin.push(rollout);
        } else {
            on_policy.push(rollout);
        }
    }

    if on_policy.len() < on_policy_needed {
        return Err(PipelineError::InsufficientPool {
            pool: "on_policy",
            required: on_policy_needed,
            available: on_policy.len(),
        });
    }
    if hard_margin.len() < hard_margin_needed {
        return Err(PipelineError::InsufficientPool {
            pool: "hard_margin",
            required: hard_margin_needed,
            available: hard_margin.len(),
        });
    }

    on_policy.sort_by(|a, b| deterministic_rollout_cmp(a, b));
    hard_margin.sort_by(|a, b| deterministic_rollout_cmp(a, b));

    let mut selected = Vec::with_capacity(config.total_samples);
    for rollout in on_policy.into_iter().take(on_policy_needed) {
        selected.push(rollout.clone());
    }
    for rollout in hard_margin.into_iter().take(hard_margin_needed) {
        selected.push(rollout.clone());
    }

    Ok(selected)
}

fn push_checked<F>(
    buf: &mut String,
    chunk: &str,
    max_bytes: usize,
    make_err: F,
) -> Result<(), PipelineError>
where
    F: FnOnce(usize) -> PipelineError,
{
    let Some(next_len) = buf.len().checked_add(chunk.len()) else {
        return Err(make_err(usize::MAX));
    };
    if next_len > max_bytes {
        return Err(make_err(next_len));
    }
    buf.push_str(chunk);
    Ok(())
}

/// Escapes `input` as a quoted RFC 8259 JSON string into `buf`, enforcing `max_bytes`
/// before every append.
fn push_json_string<F>(
    buf: &mut String,
    input: &str,
    max_bytes: usize,
    make_err: &F,
) -> Result<(), PipelineError>
where
    F: Fn(usize) -> PipelineError,
{
    push_checked(buf, "\"", max_bytes, make_err)?;
    let mut scratch = [0u8; 4];
    for ch in input.chars() {
        match ch {
            '"' => push_checked(buf, "\\\"", max_bytes, make_err)?,
            '\\' => push_checked(buf, "\\\\", max_bytes, make_err)?,
            '\u{0008}' => push_checked(buf, "\\b", max_bytes, make_err)?,
            '\u{000C}' => push_checked(buf, "\\f", max_bytes, make_err)?,
            '\n' => push_checked(buf, "\\n", max_bytes, make_err)?,
            '\r' => push_checked(buf, "\\r", max_bytes, make_err)?,
            '\t' => push_checked(buf, "\\t", max_bytes, make_err)?,
            c if must_escape_json_codepoint(c) => {
                let hex = format!("\\u{:04x}", c as u32);
                push_checked(buf, &hex, max_bytes, make_err)?;
            }
            c => {
                let encoded = c.encode_utf8(&mut scratch);
                push_checked(buf, encoded, max_bytes, make_err)?;
            }
        }
    }
    push_checked(buf, "\"", max_bytes, make_err)?;
    Ok(())
}

fn push_json_str_field<F>(
    buf: &mut String,
    prefix: &str,
    value: &str,
    max_bytes: usize,
    make_err: &F,
) -> Result<(), PipelineError>
where
    F: Fn(usize) -> PipelineError,
{
    push_checked(buf, prefix, max_bytes, make_err)?;
    push_json_string(buf, value, max_bytes, make_err)
}

fn render_record_with_cap(
    rollout: &CotRollout,
    max_record_bytes: usize,
) -> Result<String, PipelineError> {
    let mut rec = String::new();
    let rec_err = |bytes: usize| PipelineError::RecordTooLarge {
        task_id: rollout.task_id.clone(),
        bytes,
        max_bytes: max_record_bytes,
    };

    let str_fields = [
        ("{\"task_id\":", rollout.task_id.as_str()),
        (",\"prompt\":", rollout.prompt.as_str()),
        (",\"target\":", rollout.target.as_str()),
        (",\"bottleneck\":", rollout.bottleneck.as_str()),
        (",\"stride_or_reuse\":", rollout.stride_or_reuse.as_str()),
        (",\"why_step\":", rollout.why_step.as_str()),
        (",\"step\":", rollout.step.as_str()),
    ];
    for (prefix, val) in str_fields {
        push_json_str_field(&mut rec, prefix, val, max_record_bytes, &rec_err)?;
    }

    let ratio_str = format!("{}", rollout.speedup_ratio);
    let tail_tokens = [
        ",\"speedup_ratio\":",
        ratio_str.as_str(),
        ",\"verified\":",
        if rollout.verified { "true" } else { "false" },
        ",\"hard_margin\":",
        if rollout.hard_margin { "true" } else { "false" },
        "}\n",
    ];
    for token in tail_tokens {
        push_checked(&mut rec, token, max_record_bytes, rec_err)?;
    }
    Ok(rec)
}

/// Renders validated rollouts as strict RFC 8259 JSONL using the default byte caps
/// ([`MAX_RECORD_BYTES`] and [`MAX_DATASET_BYTES`]).
///
/// # Errors
///
/// Returns a [`PipelineError`] if `rollouts` is empty, if any rollout fails
/// validation, or if any record or the total dataset would exceed its byte cap.
pub fn render_jsonl(rollouts: &[CotRollout]) -> Result<String, PipelineError> {
    render_jsonl_with_caps(rollouts, MAX_RECORD_BYTES, MAX_DATASET_BYTES)
}

/// Renders validated rollouts as strict RFC 8259 JSONL with explicit per-record
/// and total-dataset byte caps checked incrementally before every append.
///
/// # Errors
///
/// Returns a [`PipelineError`] if `rollouts` is empty, if any rollout fails
/// validation, or if any record or the total dataset would exceed the given caps.
pub fn render_jsonl_with_caps(
    rollouts: &[CotRollout],
    max_record_bytes: usize,
    max_dataset_bytes: usize,
) -> Result<String, PipelineError> {
    if rollouts.is_empty() {
        return Err(PipelineError::EmptyTrainSplit);
    }

    let mut out = String::new();
    for rollout in rollouts {
        rollout.validate()?;
        let rec = render_record_with_cap(rollout, max_record_bytes)?;
        push_checked(&mut out, &rec, max_dataset_bytes, |bytes| {
            PipelineError::DatasetTooLarge {
                bytes,
                max_bytes: max_dataset_bytes,
            }
        })?;
    }
    Ok(out)
}

/// Returns a deterministic built-in sample dataset (10 verified rollouts covering
/// all 5 lowering targets with an 80/20 on-policy/hard-margin split, plus 3
/// disjoint sealed evaluation tasks).
#[must_use]
pub fn sample_dataset() -> (Vec<CotRollout>, Vec<SealedTask>) {
    let train = vec![
        CotRollout {
            task_id: "cot-rust-001".to_owned(),
            prompt: "Optimize inner dot product loop over contiguous f64 slices".to_owned(),
            target: LowerTarget::Rust,
            bottleneck: "bounds checks on every inner loop index stall vectorization".to_owned(),
            stride_or_reuse: "unit stride 1 across both input slices with 4-wide accumulator"
                .to_owned(),
            why_step: "zipping fixed-size chunks eliminates bounds checks and exposes SIMD lanes"
                .to_owned(),
            step: "lower loop via chunks_exact(4) with unrolled f64 accumulator".to_owned(),
            speedup_ratio: 2.4,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-ptx-002".to_owned(),
            prompt: "Fuse row-wise softmax reduction in tile shared memory".to_owned(),
            target: LowerTarget::Ptx,
            bottleneck: "two global memory passes over logits saturate HBM bandwidth".to_owned(),
            stride_or_reuse: "coalesced warp stride 32 with shared-memory tile reuse".to_owned(),
            why_step: "online max-and-sum reduction keeps each logit in registers once".to_owned(),
            step: "emit warp shfl.sync.bfly reduction before single normalization write".to_owned(),
            speedup_ratio: 3.1,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-asm-003".to_owned(),
            prompt: "Eliminate branch misprediction in branchless clamp kernel".to_owned(),
            target: LowerTarget::Asm,
            bottleneck: "unpredictable conditional jumps cause 15-cycle pipeline flushes"
                .to_owned(),
            stride_or_reuse: "sequential register stream with zero memory traffic".to_owned(),
            why_step: "conditional moves convert control dependency into 1-cycle data dependency"
                .to_owned(),
            step: "replace cmp+jl+jg pair with minsd/maxsd register instructions".to_owned(),
            speedup_ratio: 1.9,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-rattle-004".to_owned(),
            prompt: "Hoist invariant divisor reciprocals out of affine stencil".to_owned(),
            target: LowerTarget::Rattle,
            bottleneck: "floating-point division executes inside innermost stencil body".to_owned(),
            stride_or_reuse: "constant scalar reuse across all spatial grid points".to_owned(),
            why_step: "precomputing reciprocal once turns 14-cycle div into 4-cycle mul".to_owned(),
            step: "insert loop-invariant reciprocal binding in Rattle SSA preheader".to_owned(),
            speedup_ratio: 1.75,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-lean-005".to_owned(),
            prompt: "Discharge index safety proof for prefix sum scan".to_owned(),
            target: LowerTarget::Lean,
            bottleneck: "nonlinear arithmetic goal blocks omega discharge on stride bound"
                .to_owned(),
            stride_or_reuse: "inductive invariant reused across loop step i -> i + 1".to_owned(),
            why_step: "splitting linear bound lemma lets omega close both subgoals directly"
                .to_owned(),
            step: "apply Nat.lt_of_lt_of_le with monotonic prefix index invariant".to_owned(),
            speedup_ratio: 1.5,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-rust-006".to_owned(),
            prompt: "Avoid per-iteration heap allocation in histogram accumulator".to_owned(),
            target: LowerTarget::Rust,
            bottleneck: "fresh Vec allocation per bucket triggers allocator lock contention"
                .to_owned(),
            stride_or_reuse: "fixed stack array reused across all input records".to_owned(),
            why_step: "stack-allocated 256-bin array eliminates heap traffic completely".to_owned(),
            step: "replace Vec::with_capacity with [u64; 256] stack accumulator".to_owned(),
            speedup_ratio: 2.8,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-ptx-007".to_owned(),
            prompt: "Pack quantized weights for 128-bit vectorized loads".to_owned(),
            target: LowerTarget::Ptx,
            bottleneck: "32-bit scalar loads underutilize memory transaction width".to_owned(),
            stride_or_reuse: "16-byte aligned stride with 4-element register reuse".to_owned(),
            why_step: "widening to ld.global.v4.u32 quarters load instruction issue count"
                .to_owned(),
            step: "align weight buffer to 16 bytes and emit ld.global.v4.u32".to_owned(),
            speedup_ratio: 2.2,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-asm-008".to_owned(),
            prompt: "Unroll CRC32C folding loop to hide instruction latency".to_owned(),
            target: LowerTarget::Asm,
            bottleneck: "serial 3-cycle crc32 dependency chain limits throughput to 1/3".to_owned(),
            stride_or_reuse: "three independent 8-byte lanes strided by 24 bytes".to_owned(),
            why_step: "independent accumulators saturate execution ports before final combine"
                .to_owned(),
            step: "schedule 3-way interleaved crc32q lanes followed by polynomial fold".to_owned(),
            speedup_ratio: 2.6,
            verified: true,
            hard_margin: false,
        },
        CotRollout {
            task_id: "cot-rattle-009".to_owned(),
            prompt: "Tile matrix transpose to prevent L1 cache set conflict misses".to_owned(),
            target: LowerTarget::Rattle,
            bottleneck: "power-of-two column stride causes severe 8-way set thrashing".to_owned(),
            stride_or_reuse: "16x16 cache-resident tile reused across row and column writes"
                .to_owned(),
            why_step: "blocking into 16x16 tiles keeps active working set inside L1d".to_owned(),
            step: "apply 2D loop tiling with tile_m=16 tile_n=16 in Rattle IR".to_owned(),
            speedup_ratio: 3.4,
            verified: true,
            hard_margin: true,
        },
        CotRollout {
            task_id: "cot-lean-010".to_owned(),
            prompt: "Prove associative regrouping of modular ring sum for SIMD reduction"
                .to_owned(),
            target: LowerTarget::Lean,
            bottleneck: "left-folded sum differs syntactically from 4-lane tree reduction"
                .to_owned(),
            stride_or_reuse: "reusable ring-associativity lemma over UInt64 modular addition"
                .to_owned(),
            why_step: "lifting associativity and commutativity justifies lane-parallel folding"
                .to_owned(),
            step: "rewrite with UInt64.add_assoc and UInt64.add_comm over 4-way split".to_owned(),
            speedup_ratio: 1.85,
            verified: true,
            hard_margin: true,
        },
    ];

    let sealed = vec![
        SealedTask {
            task_id: "sealed-eval-001".to_owned(),
            prompt: "Synthesize sparse triangular solver schedule for compressed column matrices"
                .to_owned(),
        },
        SealedTask {
            task_id: "sealed-eval-002".to_owned(),
            prompt: "Construct verified radix sort permutation proof over bounded unsigned keys"
                .to_owned(),
        },
        SealedTask {
            task_id: "sealed-eval-003".to_owned(),
            prompt: "Generate pipelined radix-4 Cooley-Tukey butterfly stage in GPU registers"
                .to_owned(),
        },
    ];

    (train, sealed)
}

/// Runs the full sample pipeline: sealed-split gate, 80/20 SFT mixture, and JSONL render.
///
/// # Errors
///
/// Returns a [`PipelineError`] if any stage fails.
pub fn verify_sample_pipeline() -> Result<String, PipelineError> {
    let (train, sealed) = sample_dataset();
    check_sealed_split(&train, &sealed)?;
    let mixture = build_sft_mixture(&train, MixtureConfig::default_80_20(train.len()))?;
    render_jsonl(&mixture)
}

/// Pure-Rust SHA-256 implementation (FIPS 180-4) for deterministic prompt hashing.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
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

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut digest = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_rollout(id: &str, hard_margin: bool, speedup: f64) -> CotRollout {
        CotRollout {
            task_id: id.to_owned(),
            prompt: format!("Optimize kernel {id} for cache locality and throughput"),
            target: LowerTarget::Rust,
            bottleneck: "redundant bounds checks in inner loop".to_owned(),
            stride_or_reuse: "unit stride 1 across contiguous slice".to_owned(),
            why_step: "chunked iteration removes bounds checks".to_owned(),
            step: "use chunks_exact(4) accumulator".to_owned(),
            speedup_ratio: speedup,
            verified: true,
            hard_margin,
        }
    }

    #[test]
    fn sample_pipeline_passes_end_to_end() {
        let jsonl = verify_sample_pipeline().expect("sample pipeline must pass");
        let lines: Vec<&str> = jsonl.lines().collect();
        assert_eq!(lines.len(), 10);
        for line in &lines {
            assert!(line.starts_with('{') && line.ends_with('}'));
            assert!(line.contains("\"bottleneck\":"));
            assert!(line.contains("\"stride_or_reuse\":"));
            assert!(line.contains("\"why_step\":"));
            assert!(line.contains("\"step\":"));
        }
    }

    #[test]
    fn rejects_unverified_rollout() {
        let mut r = valid_rollout("task-unverified", false, 1.5);
        r.verified = false;
        assert_eq!(
            r.validate(),
            Err(PipelineError::UnverifiedRollout {
                task_id: "task-unverified".to_owned()
            })
        );
    }

    #[test]
    fn rejects_empty_and_whitespace_only_slots() {
        let mut r = valid_rollout("task-empty", false, 1.2);
        r.bottleneck.clear();
        assert_eq!(
            r.validate(),
            Err(PipelineError::EmptyField {
                field: "bottleneck"
            })
        );

        let mut r2 = valid_rollout("task-ws", false, 1.2);
        r2.stride_or_reuse = "   ".to_owned();
        assert_eq!(
            r2.validate(),
            Err(PipelineError::WhitespaceOnlyField {
                field: "stride_or_reuse"
            })
        );

        let mut r3 = valid_rollout("task-ws-why", false, 1.2);
        r3.why_step = "  ".to_owned();
        assert_eq!(
            r3.validate(),
            Err(PipelineError::WhitespaceOnlyField { field: "why_step" })
        );

        let mut r4 = valid_rollout("task-empty-step", false, 1.2);
        r4.step.clear();
        assert_eq!(
            r4.validate(),
            Err(PipelineError::EmptyField { field: "step" })
        );
    }

    #[test]
    fn rejects_non_finite_and_non_positive_speedup() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, -1.25] {
            let mut r = valid_rollout("task-speed", false, bad);
            r.speedup_ratio = bad;
            assert!(
                matches!(r.validate(), Err(PipelineError::InvalidSpeedupRatio { .. })),
                "expected InvalidSpeedupRatio for {bad}"
            );
        }
    }

    #[test]
    fn rejects_control_bidi_and_invisible_characters() {
        let hostile_chars = [
            '\0',
            '\n',
            '\r',
            '\t',
            '\u{007F}',
            '\u{0085}',
            '\u{2028}',
            '\u{2029}',
            '\u{202E}',  // RLO Bidi override
            '\u{2066}',  // LRI Bidi isolate
            '\u{206A}',  // deprecated Cf inhibit symmetric swapping
            '\u{200B}',  // ZWSP
            '\u{3164}',  // Hangul filler
            '\u{FE00}',  // Variation Selector-1
            '\u{FEFF}',  // BOM
            '\u{E0100}', // Variation Selector Supplement
        ];
        for ch in hostile_chars {
            let mut r = valid_rollout("task-hostile", false, 1.4);
            r.why_step = format!("valid prefix {ch} suffix");
            assert_eq!(
                r.validate(),
                Err(PipelineError::ForbiddenCharacter {
                    field: "why_step",
                    codepoint: ch as u32
                })
            );
        }
    }

    #[test]
    fn rejects_oversized_fields() {
        let mut r = valid_rollout("task-big", false, 1.4);
        r.step = "a".repeat(MAX_FIELD_BYTES + 1);
        assert_eq!(
            r.validate(),
            Err(PipelineError::FieldTooLarge {
                field: "step",
                bytes: MAX_FIELD_BYTES + 1,
                max_bytes: MAX_FIELD_BYTES
            })
        );
    }

    #[test]
    fn sealed_split_rejects_empty_splits_anti_vacuity() {
        let (train, sealed) = sample_dataset();
        assert_eq!(
            check_sealed_split(&[], &sealed),
            Err(PipelineError::EmptyTrainSplit)
        );
        assert_eq!(
            check_sealed_split(&train, &[]),
            Err(PipelineError::EmptySealedSplit)
        );
    }

    #[test]
    fn sealed_split_rejects_shared_task_id() {
        let train = vec![valid_rollout("shared-01", false, 2.0)];
        let sealed = vec![SealedTask {
            task_id: "shared-01".to_owned(),
            prompt: "Completely unrelated sealed benchmark task description".to_owned(),
        }];
        assert_eq!(
            check_sealed_split(&train, &sealed),
            Err(PipelineError::LeakageTaskId {
                task_id: "shared-01".to_owned()
            })
        );
    }

    #[test]
    fn sealed_split_rejects_normalized_prompt_hash_leak() {
        let mut r = valid_rollout("train-hash", false, 2.0);
        r.prompt = "Synthesize sparse triangular solver schedule for compressed column matrices!"
            .to_owned();
        let sealed = vec![SealedTask {
            task_id: "sealed-hash".to_owned(),
            prompt:
                "  SYNTHESIZE   sparse, triangular-solver schedule for compressed column matrices  "
                    .to_owned(),
        }];
        assert_eq!(
            check_sealed_split(&[r], &sealed),
            Err(PipelineError::LeakagePromptHash {
                train_task_id: "train-hash".to_owned(),
                sealed_task_id: "sealed-hash".to_owned()
            })
        );
    }

    #[test]
    fn sealed_split_rejects_five_gram_overlap() {
        let mut r = valid_rollout("train-5gram", false, 2.0);
        r.prompt =
            "Rewrite the loop using sparse triangular solver schedule for matrices".to_owned();
        let sealed = vec![SealedTask {
            task_id: "sealed-5gram".to_owned(),
            prompt: "Benchmark a sparse triangular solver schedule for compressed formats"
                .to_owned(),
        }];
        assert_eq!(
            check_sealed_split(&[r], &sealed),
            Err(PipelineError::LeakageNgramOverlap {
                train_task_id: "train-5gram".to_owned(),
                sealed_task_id: "sealed-5gram".to_owned(),
                ngram: "sparse triangular solver schedule for".to_owned()
            })
        );
    }

    #[test]
    fn sealed_split_rejects_short_prompt_exact_match() {
        let mut r = valid_rollout("train-short", false, 2.0);
        r.prompt = "FFT radix-4 kernel!".to_owned();
        let sealed = vec![SealedTask {
            task_id: "sealed-short".to_owned(),
            prompt: "fft RADIX 4 kernel".to_owned(),
        }];
        assert_eq!(
            check_sealed_split(&[r], &sealed),
            Err(PipelineError::LeakageShortPromptExact {
                train_task_id: "train-short".to_owned(),
                sealed_task_id: "sealed-short".to_owned()
            })
        );
    }

    #[test]
    fn mixture_80_20_is_deterministic_under_input_permutation() {
        let (train, _) = sample_dataset();
        let mut reversed = train.clone();
        reversed.reverse();

        let mix_a =
            build_sft_mixture(&train, MixtureConfig::default_80_20(5)).expect("mix_a succeeds");
        let mix_b =
            build_sft_mixture(&reversed, MixtureConfig::default_80_20(5)).expect("mix_b succeeds");

        assert_eq!(mix_a, mix_b);
        assert_eq!(mix_a.len(), 5);
        assert_eq!(mix_a.iter().filter(|r| !r.hard_margin).count(), 4);
        assert_eq!(mix_a.iter().filter(|r| r.hard_margin).count(), 1);
        // Top hard-margin candidate has speedup 3.4 (cot-rattle-009)
        assert_eq!(mix_a[4].task_id, "cot-rattle-009");
    }

    #[test]
    fn mixture_rejects_bad_ratios_and_insufficient_pools() {
        let (train, _) = sample_dataset();
        assert!(matches!(
            build_sft_mixture(&train, MixtureConfig::default_80_20(3)),
            Err(PipelineError::InvalidMixtureConfig { .. })
        ));
        assert!(matches!(
            build_sft_mixture(
                &train,
                MixtureConfig {
                    total_samples: 10,
                    on_policy_pct: 70,
                    hard_margin_pct: 20,
                }
            ),
            Err(PipelineError::InvalidMixtureConfig { .. })
        ));
        assert_eq!(
            build_sft_mixture(&train, MixtureConfig::default_80_20(15)),
            Err(PipelineError::InsufficientPool {
                pool: "on_policy",
                required: 12,
                available: 8
            })
        );
    }

    #[test]
    fn json_string_escaper_handles_c0_del_c1_ls_ps_and_bidi() {
        let mut out = String::new();
        let err_fn = |bytes: usize| PipelineError::DatasetTooLarge {
            bytes,
            max_bytes: 1024,
        };
        let hostile = "a\"\\b\x00\x08\x0c\n\r\t\x1f\x7f\u{0085}\u{2028}\u{2029}\u{202E}\u{2066}";
        push_json_string(&mut out, hostile, 1024, &err_fn).expect("escape succeeds");
        assert_eq!(
            out,
            "\"a\\\"\\\\b\\u0000\\b\\f\\n\\r\\t\\u001f\\u007f\\u0085\\u2028\\u2029\\u202e\\u2066\""
        );
    }

    #[test]
    fn render_jsonl_enforces_record_and_dataset_byte_caps() {
        let (train, _) = sample_dataset();
        assert!(matches!(
            render_jsonl_with_caps(&train[..1], 64, MAX_DATASET_BYTES),
            Err(PipelineError::RecordTooLarge { .. })
        ));
        let single_len = render_jsonl(&train[..1]).expect("single renders").len();
        assert!(matches!(
            render_jsonl_with_caps(&train[..2], MAX_RECORD_BYTES, single_len + 10),
            Err(PipelineError::DatasetTooLarge { .. })
        ));
    }

    #[test]
    fn normalize_prompt_tokens_is_idempotent_under_unicode_case_folding() {
        for upper in ["İndex stride loop", "ΛΟΓΟΣ kernel"] {
            let lower = upper.to_lowercase();
            let t_upper = normalize_prompt_tokens("prompt", upper).expect("upper normalizes");
            let t_lower = normalize_prompt_tokens("prompt", &lower).expect("lower normalizes");
            assert_eq!(t_upper, t_lower);
        }
    }

    #[test]
    fn sha256_matches_nist_abc_vector() {
        let digest = sha256(b"abc");
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
