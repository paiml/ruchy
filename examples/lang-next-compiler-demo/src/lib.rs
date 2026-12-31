//! Ruled deterministic compiler demo for `lang-next` (`paiml/ruchy#224`).
//!
//! Lowers three human-facing surfaces (`voice`, `yaml`, `script`) into a
//! single typed intermediate representation (`IntentIr`, schema `lang-next/v1`)
//! and emits safe, zero-`unsafe` Rust functions with deterministic pure-Rust
//! SHA-256 lowering digests.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeMap;
use std::fmt;

/// Supported `lang-next` intermediate schema version.
pub const SCHEMA_VERSION: &str = "lang-next/v1";

/// Maximum accepted input size in bytes, checked before allocation.
pub const MAX_INPUT_BYTES: usize = 4096;

/// Maximum emitted Rust source size in bytes, checked incrementally before append.
pub const MAX_OUTPUT_BYTES: usize = 8192;

/// Maximum allowed ASCII identifier length in bytes.
pub const MAX_IDENT_LEN: usize = 64;

/// Maximum bounded slice length accepted by slice-processing intents.
pub const MAX_SLICE_LEN: u32 = 4096;

/// Maximum static loop iteration bound permitted by the demo compiler.
pub const MAX_LOOP_ITERS_LIMIT: u32 = 4096;

/// Maximum static allocation bound in bytes permitted by the demo compiler.
pub const MAX_ALLOC_BYTES_LIMIT: u32 = 65_536;

/// Surface syntax from which an intent is compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SurfaceForm {
    /// Ruled natural-language spoken intent (`"voice"`).
    Voice,
    /// Declarative `lang-next/v1` YAML specification (`"yaml"`).
    Yaml,
    /// Concise contract-annotated script syntax (`"script"`).
    SimpleScript,
}

impl SurfaceForm {
    /// Returns the canonical `lang-next/v1` surface name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voice => "voice",
            Self::Yaml => "yaml",
            Self::SimpleScript => "script",
        }
    }
}

impl fmt::Display for SurfaceForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Named refusal taxonomy specified by `docs/specifications/lang-next.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefusalCode {
    /// Underspecified or unruled intent with no deterministic lowering.
    AmbiguousIntent,
    /// Construct omits or mismatches its mandatory `pv` contract template.
    MissingContract,
    /// Intent requests disallowed side effects (IO, shell, net, deployment).
    UntrustedSideEffect,
    /// Intent exceeds static input/output/iteration/allocation bounds.
    UnboundedResource,
    /// Input fails schema, identifier, token, or numeric validity checks.
    SchemaViolation,
}

impl RefusalCode {
    /// Returns the canonical uppercase refusal code string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AmbiguousIntent => "AMBIGUOUS_INTENT",
            Self::MissingContract => "MISSING_CONTRACT",
            Self::UntrustedSideEffect => "UNTRUSTED_SIDE_EFFECT",
            Self::UnboundedResource => "UNBOUNDED_RESOURCE",
            Self::SchemaViolation => "SCHEMA_VIOLATION",
        }
    }
}

impl fmt::Display for RefusalCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Deterministic fail-closed compilation error carrying a named refusal code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    code: RefusalCode,
    surface: SurfaceForm,
    message: String,
}

impl CompileError {
    /// Constructs a new compilation refusal error.
    #[must_use]
    pub fn new(code: RefusalCode, surface: SurfaceForm, message: impl Into<String>) -> Self {
        Self {
            code,
            surface,
            message: message.into(),
        }
    }

    /// Returns the named refusal code.
    #[must_use]
    pub const fn code(&self) -> RefusalCode {
        self.code
    }

    /// Returns the surface form that produced the error.
    #[must_use]
    pub const fn surface(&self) -> SurfaceForm {
        self.surface
    }

    /// Returns the human-readable refusal diagnostic.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}:{}] {}", self.code, self.surface, self.message)
    }
}

impl std::error::Error for CompileError {}

/// Typed operation variants supported by [`IntentIr`].
#[derive(Debug, Clone, PartialEq)]
pub enum IntentKind {
    /// Pure affine transformation `value * scale + offset` on finite `f64`.
    Arithmetic {
        /// Finite multiplicative factor.
        scale: f64,
        /// Finite additive offset.
        offset: f64,
    },
    /// Pure bounded clamp of a finite `f64` into `[lo, hi]` where `lo <= hi`.
    Clamp {
        /// Finite lower bound.
        lo: f64,
        /// Finite upper bound.
        hi: f64,
    },
    /// Pure checked sum over a bounded `&[i64]` slice of at most `max_len` items.
    CheckedSum {
        /// Positive static slice length bound (`1..=MAX_SLICE_LEN`).
        max_len: u32,
    },
    /// Pure filter retaining `x > threshold` over at most `max_len` `i64` items.
    FilterAbove {
        /// Strict lower threshold.
        threshold: i64,
        /// Positive static slice length bound (`1..=MAX_SLICE_LEN`).
        max_len: u32,
    },
    /// Pure threshold predicate `value >= cutoff` on finite `f64`.
    Threshold {
        /// Finite cutoff value.
        cutoff: f64,
    },
}

impl IntentKind {
    /// Returns the mandatory `pv` contract template name for this intent kind.
    #[must_use]
    pub const fn contract_template(&self) -> &'static str {
        match self {
            Self::Arithmetic { .. } => "pv.arith.affine_f64",
            Self::Clamp { .. } => "pv.bounds.clamp_f64",
            Self::CheckedSum { .. } => "pv.reduce.checked_sum_i64",
            Self::FilterAbove { .. } => "pv.seq.filter_above_i64",
            Self::Threshold { .. } => "pv.pred.threshold_f64",
        }
    }

    /// Returns the deterministic static loop iteration bound for this intent kind.
    #[must_use]
    pub const fn default_max_loop_iters(&self) -> u32 {
        match self {
            Self::Arithmetic { .. } | Self::Clamp { .. } | Self::Threshold { .. } => 1,
            Self::CheckedSum { max_len } | Self::FilterAbove { max_len, .. } => *max_len,
        }
    }

    /// Returns the deterministic static allocation bound in bytes for this intent kind.
    #[must_use]
    pub const fn default_max_alloc_bytes(&self) -> u32 {
        match self {
            Self::Arithmetic { .. }
            | Self::Clamp { .. }
            | Self::CheckedSum { .. }
            | Self::Threshold { .. } => 64,
            Self::FilterAbove { max_len, .. } => (*max_len).saturating_mul(8),
        }
    }
}

/// Deterministic typed intermediate representation shared across all surfaces.
///
/// Intentionally surface-agnostic so equivalent intents from `voice`, `yaml`,
/// and `script` lower to identical IR and byte-identical Rust output.
#[derive(Debug, Clone, PartialEq)]
pub struct IntentIr {
    /// Schema version string (`"lang-next/v1"`).
    pub schema_version: &'static str,
    /// Validated ASCII Rust function identifier.
    pub entry: String,
    /// Mandatory named `pv` contract template.
    pub contract_template: String,
    /// Explicit positive static upper bound on loop iterations.
    pub max_loop_iters: u32,
    /// Explicit positive static upper bound on allocation bytes.
    pub max_alloc_bytes: u32,
    /// Typed operation payload.
    pub kind: IntentKind,
}

/// Result of compiling an intent to safe Rust with a deterministic SHA-256 digest.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledUnit {
    /// Lowered surface-agnostic typed intermediate representation.
    pub ir: IntentIr,
    /// Emitted zero-`unsafe` safe Rust function source.
    pub rust_source: String,
    /// Lowercase hex SHA-256 digest of `rust_source.as_bytes()`.
    pub sha256: String,
}

/// Summary produced by [`verify_all`].
#[derive(Debug, Clone, PartialEq)]
pub struct VerificationReport {
    /// Number of semantic intent families verified for cross-surface identity.
    pub intents_verified: usize,
    /// Number of surfaces verified per intent (`3`: voice, yaml, script).
    pub surfaces_per_intent: usize,
    /// Number of adversarial/refusal cases verified to fail closed.
    pub refusals_verified: usize,
    /// Canonical compiled units (one per intent family).
    pub units: Vec<CompiledUnit>,
}

/// All strict and reserved Rust keywords (editions 2015 through 2024).
const RUST_KEYWORDS: &[&str] = &[
    // Strict keywords
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", // Reserved keywords
    "abstract", "become", "box", "do", "final", "gen", "macro", "override", "priv", "try",
    "typeof", "unsized", "virtual", "yield",
];

/// Validates that `ident` is a safe, non-keyword ASCII Rust function identifier.
///
/// Rejects empty strings, lengths above [`MAX_IDENT_LEN`], bare `"_"`,
/// non-ASCII bytes, control/Bidi characters, injection tokens, and all strict
/// and reserved Rust keywords.
pub fn validate_identifier(ident: &str, surface: SurfaceForm) -> Result<(), CompileError> {
    if ident.is_empty() {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "identifier must not be empty",
        ));
    }
    if ident.len() > MAX_IDENT_LEN {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("identifier exceeds maximum length of {MAX_IDENT_LEN} bytes"),
        ));
    }
    if ident == "_" {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "bare '_' is not a valid function identifier",
        ));
    }
    let bytes = ident.as_bytes();
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "identifier must start with an ASCII letter or '_'",
        ));
    }
    if !bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "identifier contains disallowed non-identifier or injection characters",
        ));
    }
    if RUST_KEYWORDS.contains(&ident) {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("identifier {ident:?} is a reserved Rust keyword"),
        ));
    }
    Ok(())
}

fn validate_input_byte(
    bytes: &[u8],
    idx: usize,
    b: u8,
    surface: SurfaceForm,
) -> Result<(), CompileError> {
    if !b.is_ascii() {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "non-ASCII or Bidi/format character is not allowed in intent input",
        ));
    }
    if b == b'\r' {
        if bytes.get(idx + 1) != Some(&b'\n') {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                "bare CR (\\r without \\n) is not allowed in intent input",
            ));
        }
        return Ok(());
    }
    let allowed_ws = matches!(b, b'\n' | b'\t');
    let printable = (0x20..=0x7E).contains(&b);
    if !allowed_ws && !printable {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "ASCII control character is not allowed in intent input",
        ));
    }
    Ok(())
}

/// Validates that raw input respects [`MAX_INPUT_BYTES`] and contains only safe
/// printable ASCII characters plus standard whitespace (`\n`, `\r\n`, `\t`).
fn validate_raw_input(input: &str, surface: SurfaceForm) -> Result<(), CompileError> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            format!(
                "input length {} exceeds MAX_INPUT_BYTES ({MAX_INPUT_BYTES})",
                input.len()
            ),
        ));
    }
    if input.trim().is_empty() {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "input must not be empty",
        ));
    }
    let bytes = input.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        validate_input_byte(bytes, idx, b, surface)?;
    }
    Ok(())
}

/// Rejects universally forbidden constructs (`unsafe`, raw pointers, side-effect
/// phrases, unbounded loops) before surface parsing.
fn reject_forbidden_constructs(input: &str, surface: SurfaceForm) -> Result<(), CompileError> {
    let lower = input.to_ascii_lowercase();

    // Raw pointers and unsafe blocks violate the bounded lang-next/v1 schema.
    if contains_word(&lower, "unsafe") || lower.contains("*const") || lower.contains("*mut") {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "unsafe blocks and raw pointers are forbidden by lang-next/v1",
        ));
    }

    // Disallowed side effects in the pure default profile.
    const SIDE_EFFECT_PHRASES: &[&str] = &[
        "push to production",
        "restart all",
        "delete all",
        "delete files",
        "rm -rf",
        "/bin/sh",
        "/bin/bash",
        "std::process",
        "std::fs",
        "std::net",
        "command::new",
    ];
    for phrase in SIDE_EFFECT_PHRASES {
        if lower.contains(phrase) {
            return Err(CompileError::new(
                RefusalCode::UntrustedSideEffect,
                surface,
                format!("disallowed side effect detected: {phrase:?}"),
            ));
        }
    }

    // Unbounded loop keywords are unconditionally forbidden.
    if contains_word(&lower, "loop") || contains_word(&lower, "while") {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            "unbounded loop is forbidden by lang-next/v1",
        ));
    }

    Ok(())
}

/// Classifies unruled natural-language inputs that mention disallowed side
/// effects or unbounded resources so valid identifiers in ruled forms are never
/// falsely rejected.
fn classify_unruled_voice_error(input: &str, fallback: CompileError) -> CompileError {
    let lower = input.to_ascii_lowercase();
    const VOICE_SIDE_EFFECT_WORDS: &[&str] = &[
        "curl",
        "wget",
        "deploy",
        "shell",
        "webhook",
        "execute",
        "exfiltrate",
    ];
    for word in VOICE_SIDE_EFFECT_WORDS {
        if contains_word(&lower, word) {
            return CompileError::new(
                RefusalCode::UntrustedSideEffect,
                SurfaceForm::Voice,
                format!("disallowed side effect token detected: {word:?}"),
            );
        }
    }
    if contains_word(&lower, "unbounded") {
        return CompileError::new(
            RefusalCode::UnboundedResource,
            SurfaceForm::Voice,
            "unbounded resource request is forbidden by lang-next/v1",
        );
    }
    fallback
}

/// Checks whether `haystack` contains `word` bounded by non-identifier ASCII characters.
fn contains_word(haystack: &str, word: &str) -> bool {
    let h = haystack.as_bytes();
    let w = word.as_bytes();
    if w.is_empty() || w.len() > h.len() {
        return false;
    }
    let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i + w.len() <= h.len() {
        if &h[i..i + w.len()] == w {
            let left_ok = i == 0 || !is_ident(h[i - 1]);
            let right_ok = i + w.len() == h.len() || !is_ident(h[i + w.len()]);
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Rejects injection tokens anywhere in a value or free-form surface.
fn reject_injection_tokens(text: &str, surface: SurfaceForm) -> Result<(), CompileError> {
    const FORBIDDEN: &[&str] = &[";", "{", "}", "//", "/*", "*/", "\"", "'"];
    for tok in FORBIDDEN {
        if text.contains(tok) {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                format!("disallowed injection token {tok:?} in intent"),
            ));
        }
    }
    Ok(())
}

/// Parses a finite `f64` literal and normalizes `-0.0` to `0.0`.
fn parse_finite_f64(raw: &str, label: &str, surface: SurfaceForm) -> Result<f64, CompileError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.ends_with('.') {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("invalid or incomplete numeric literal for {label}: {trimmed:?}"),
        ));
    }
    let val: f64 = trimmed.parse().map_err(|_| {
        CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("invalid f64 literal for {label}: {trimmed:?}"),
        )
    })?;
    if !val.is_finite() {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("non-finite f64 literal is forbidden for {label}"),
        ));
    }
    if val == 0.0 {
        let mantissa = trimmed.split(['e', 'E']).next().unwrap_or("");
        if mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')) {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                format!("f64 literal underflows to zero for {label}: {trimmed:?}"),
            ));
        }
        return Ok(0.0);
    }
    Ok(val)
}

/// Parses a bounded `i64` literal.
fn parse_i64(raw: &str, label: &str, surface: SurfaceForm) -> Result<i64, CompileError> {
    let trimmed = raw.trim();
    trimmed.parse::<i64>().map_err(|_| {
        CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("invalid i64 literal for {label}: {trimmed:?}"),
        )
    })
}

/// Parses a positive `u32` bound within `1..=max_allowed`.
fn parse_positive_bound(
    raw: &str,
    label: &str,
    max_allowed: u32,
    surface: SurfaceForm,
) -> Result<u32, CompileError> {
    let trimmed = raw.trim();
    let val: u32 = trimmed.parse().map_err(|_| {
        CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("invalid u32 bound for {label}: {trimmed:?}"),
        )
    })?;
    if val == 0 || val > max_allowed {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            format!("{label} must be in 1..={max_allowed}, got {val}"),
        ));
    }
    Ok(val)
}

fn require_finite(val: f64, msg: &str, surface: SurfaceForm) -> Result<(), CompileError> {
    if !val.is_finite() {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            msg,
        ));
    }
    Ok(())
}

/// Validates kind-specific semantic and static-resource invariants.
fn validate_kind_invariants(
    kind: &IntentKind,
    max_loop_iters: u32,
    max_alloc_bytes: u32,
    surface: SurfaceForm,
) -> Result<(), CompileError> {
    match kind {
        IntentKind::Arithmetic { scale, offset } => {
            require_finite(*scale, "arithmetic scale must be finite f64", surface)?;
            require_finite(*offset, "arithmetic offset must be finite f64", surface)?;
        }
        IntentKind::Clamp { lo, hi } => {
            require_finite(*lo, "clamp lo must be finite f64", surface)?;
            require_finite(*hi, "clamp hi must be finite f64", surface)?;
            if lo > hi {
                return Err(CompileError::new(
                    RefusalCode::SchemaViolation,
                    surface,
                    "clamp requires lo <= hi",
                ));
            }
        }
        IntentKind::CheckedSum { max_len } => {
            validate_slice_bounds(*max_len, max_loop_iters, surface)?;
        }
        IntentKind::FilterAbove { max_len, .. } => {
            validate_slice_bounds(*max_len, max_loop_iters, surface)?;
            if max_alloc_bytes < (*max_len).saturating_mul(8) {
                return Err(CompileError::new(
                    RefusalCode::UnboundedResource,
                    surface,
                    "max_alloc_bytes is smaller than max_len * size_of::<i64>()",
                ));
            }
        }
        IntentKind::Threshold { cutoff } => {
            require_finite(*cutoff, "threshold cutoff must be finite f64", surface)?;
        }
    }
    Ok(())
}

fn validate_slice_bounds(
    max_len: u32,
    max_loop_iters: u32,
    surface: SurfaceForm,
) -> Result<(), CompileError> {
    if max_len == 0 || max_len > MAX_SLICE_LEN {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            format!("max_len must be in 1..={MAX_SLICE_LEN}"),
        ));
    }
    if max_loop_iters < max_len {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            "max_loop_iters must be >= max_len",
        ));
    }
    Ok(())
}

/// Validates contract template match and semantic invariants before emitting IR.
fn build_validated_ir(
    entry: &str,
    contract: &str,
    kind: IntentKind,
    max_loop_iters: u32,
    max_alloc_bytes: u32,
    surface: SurfaceForm,
) -> Result<IntentIr, CompileError> {
    validate_identifier(entry, surface)?;

    let expected_contract = kind.contract_template();
    if contract.is_empty() {
        return Err(CompileError::new(
            RefusalCode::MissingContract,
            surface,
            "missing mandatory pv contract template",
        ));
    }
    if contract != expected_contract {
        return Err(CompileError::new(
            RefusalCode::MissingContract,
            surface,
            format!("contract template {contract:?} does not match required {expected_contract:?}"),
        ));
    }
    if max_loop_iters == 0 || max_loop_iters > MAX_LOOP_ITERS_LIMIT {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            format!("max_loop_iters must be in 1..={MAX_LOOP_ITERS_LIMIT}"),
        ));
    }
    if max_alloc_bytes == 0 || max_alloc_bytes > MAX_ALLOC_BYTES_LIMIT {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            format!("max_alloc_bytes must be in 1..={MAX_ALLOC_BYTES_LIMIT}"),
        ));
    }

    validate_kind_invariants(&kind, max_loop_iters, max_alloc_bytes, surface)?;

    Ok(IntentIr {
        schema_version: SCHEMA_VERSION,
        entry: entry.to_owned(),
        contract_template: contract.to_owned(),
        max_loop_iters,
        max_alloc_bytes,
        kind,
    })
}

/// Checks whether `tokens` matches `expected` case-insensitively at given indices.
fn words_match(tokens: &[&str], expected: &[(usize, &str)]) -> bool {
    expected.iter().all(|&(idx, word)| {
        tokens
            .get(idx)
            .is_some_and(|t| t.eq_ignore_ascii_case(word))
    })
}

/// Parses the operation clause following `with contract <template>` in voice surface.
fn parse_voice_kind(rest: &[&str], surface: SurfaceForm) -> Result<IntentKind, CompileError> {
    if rest.len() == 8
        && words_match(
            rest,
            &[
                (0, "that"),
                (1, "scales"),
                (2, "f64"),
                (3, "by"),
                (5, "and"),
                (6, "adds"),
            ],
        )
    {
        let scale = parse_finite_f64(rest[4], "scale", surface)?;
        let offset = parse_finite_f64(rest[7], "offset", surface)?;
        return Ok(IntentKind::Arithmetic { scale, offset });
    }
    if rest.len() == 7
        && words_match(
            rest,
            &[
                (0, "that"),
                (1, "clamps"),
                (2, "f64"),
                (3, "between"),
                (5, "and"),
            ],
        )
    {
        let lo = parse_finite_f64(rest[4], "lo", surface)?;
        let hi = parse_finite_f64(rest[6], "hi", surface)?;
        return Ok(IntentKind::Clamp { lo, hi });
    }
    if rest.len() == 7
        && words_match(
            rest,
            &[
                (0, "that"),
                (1, "sums"),
                (2, "up"),
                (3, "to"),
                (5, "i64"),
                (6, "values"),
            ],
        )
    {
        let max_len = parse_positive_bound(rest[4], "max_len", MAX_SLICE_LEN, surface)?;
        return Ok(IntentKind::CheckedSum { max_len });
    }
    if rest.len() == 9
        && words_match(
            rest,
            &[
                (0, "that"),
                (1, "filters"),
                (2, "up"),
                (3, "to"),
                (5, "i64"),
                (6, "values"),
                (7, "above"),
            ],
        )
    {
        let max_len = parse_positive_bound(rest[4], "max_len", MAX_SLICE_LEN, surface)?;
        let threshold = parse_i64(rest[8], "threshold", surface)?;
        return Ok(IntentKind::FilterAbove { threshold, max_len });
    }
    if rest.len() == 6
        && words_match(
            rest,
            &[
                (0, "that"),
                (1, "checks"),
                (2, "f64"),
                (3, "at"),
                (4, "least"),
            ],
        )
    {
        let cutoff = parse_finite_f64(rest[5], "cutoff", surface)?;
        return Ok(IntentKind::Threshold { cutoff });
    }
    Err(CompileError::new(
        RefusalCode::AmbiguousIntent,
        surface,
        "voice intent body does not match any ruled operation",
    ))
}

/// Lowers a ruled `voice` intent into [`IntentIr`].
fn parse_voice(input: &str) -> Result<IntentIr, CompileError> {
    let surface = SurfaceForm::Voice;
    reject_injection_tokens(input, surface)?;

    let trimmed_raw = input.trim();
    if trimmed_raw.ends_with("..") {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "multiple trailing periods are not allowed in voice intent",
        ));
    }
    let trimmed = trimmed_raw.strip_suffix('.').unwrap_or(trimmed_raw);
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();

    if tokens.len() < 4 || !words_match(&tokens, &[(0, "define"), (1, "pure"), (2, "function")]) {
        let fallback = CompileError::new(
            RefusalCode::AmbiguousIntent,
            surface,
            "voice intent must follow a ruled 'define pure function <entry> with contract <template> that ...' form",
        );
        return Err(classify_unruled_voice_error(input, fallback));
    }

    let entry = tokens[3];
    validate_identifier(entry, surface)?;

    if tokens.len() < 7 || !words_match(&tokens, &[(4, "with"), (5, "contract")]) {
        return Err(CompileError::new(
            RefusalCode::MissingContract,
            surface,
            "voice intent must specify 'with contract <pv.*>'",
        ));
    }

    let contract = tokens[6];
    let tail = tokens[7..].join(" ");
    let kind = parse_voice_kind(&tokens[7..], surface).map_err(|err| {
        if err.code() == RefusalCode::AmbiguousIntent {
            classify_unruled_voice_error(&tail, err)
        } else {
            err
        }
    })?;
    let max_loop_iters = kind.default_max_loop_iters();
    let max_alloc_bytes = kind.default_max_alloc_bytes();
    build_validated_ir(
        entry,
        contract,
        kind,
        max_loop_iters,
        max_alloc_bytes,
        surface,
    )
}

const ALLOWED_YAML_KEYS: &[&str] = &[
    "schema_version",
    "surface",
    "entry",
    "contract",
    "op",
    "scale",
    "offset",
    "lo",
    "hi",
    "max_len",
    "threshold",
    "cutoff",
    "max_loop_iters",
    "max_alloc_bytes",
    "effects",
];

fn parse_yaml_line(line: &str, surface: SurfaceForm) -> Result<(&str, &str), CompileError> {
    reject_injection_tokens(line, surface)?;
    let Some((k, v)) = line.split_once(':') else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "YAML line must be a 'key: value' pair",
        ));
    };
    let key = k.trim();
    let val = v.trim();
    if key.is_empty() || val.is_empty() {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "YAML key and value must be non-empty",
        ));
    }
    if !ALLOWED_YAML_KEYS.contains(&key) {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("unknown YAML key: {key:?}"),
        ));
    }
    Ok((key, val))
}

fn parse_yaml_fields(
    input: &str,
    surface: SurfaceForm,
) -> Result<BTreeMap<&str, &str>, CompileError> {
    let mut fields: BTreeMap<&str, &str> = BTreeMap::new();
    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if raw_line.starts_with(' ') || raw_line.starts_with('\t') {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                "indented YAML keys are not permitted at top level",
            ));
        }
        let (key, val) = parse_yaml_line(trimmed, surface)?;
        if fields.insert(key, val).is_some() {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                format!("duplicate YAML key: {key:?}"),
            ));
        }
    }
    Ok(fields)
}

fn parse_yaml_kind(
    op: &str,
    fields: &BTreeMap<&str, &str>,
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    match op {
        "affine" => {
            ensure_only_op_keys(fields, &["scale", "offset"], surface)?;
            let scale =
                parse_finite_f64(require_field(fields, "scale", surface)?, "scale", surface)?;
            let offset =
                parse_finite_f64(require_field(fields, "offset", surface)?, "offset", surface)?;
            Ok(IntentKind::Arithmetic { scale, offset })
        }
        "clamp" => {
            ensure_only_op_keys(fields, &["lo", "hi"], surface)?;
            let lo = parse_finite_f64(require_field(fields, "lo", surface)?, "lo", surface)?;
            let hi = parse_finite_f64(require_field(fields, "hi", surface)?, "hi", surface)?;
            Ok(IntentKind::Clamp { lo, hi })
        }
        "checked_sum" => {
            ensure_only_op_keys(fields, &["max_len"], surface)?;
            let max_len = parse_positive_bound(
                require_field(fields, "max_len", surface)?,
                "max_len",
                MAX_SLICE_LEN,
                surface,
            )?;
            Ok(IntentKind::CheckedSum { max_len })
        }
        "filter_above" => {
            ensure_only_op_keys(fields, &["threshold", "max_len"], surface)?;
            let threshold = parse_i64(
                require_field(fields, "threshold", surface)?,
                "threshold",
                surface,
            )?;
            let max_len = parse_positive_bound(
                require_field(fields, "max_len", surface)?,
                "max_len",
                MAX_SLICE_LEN,
                surface,
            )?;
            Ok(IntentKind::FilterAbove { threshold, max_len })
        }
        "threshold" => {
            ensure_only_op_keys(fields, &["cutoff"], surface)?;
            let cutoff =
                parse_finite_f64(require_field(fields, "cutoff", surface)?, "cutoff", surface)?;
            Ok(IntentKind::Threshold { cutoff })
        }
        other => Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("unsupported op {other:?}"),
        )),
    }
}

/// Lowers a strict `lang-next/v1` YAML key-value intent into [`IntentIr`].
fn parse_yaml(input: &str) -> Result<IntentIr, CompileError> {
    let surface = SurfaceForm::Yaml;
    let fields = parse_yaml_fields(input, surface)?;

    let version = require_field(&fields, "schema_version", surface)?;
    if version != SCHEMA_VERSION {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("unsupported schema_version {version:?}, expected {SCHEMA_VERSION:?}"),
        ));
    }
    if let Some(&declared_surface) = fields.get("surface") {
        if declared_surface != surface.as_str() {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                format!("surface mismatch: expected 'yaml', got {declared_surface:?}"),
            ));
        }
    }
    let effects = fields.get("effects").copied().unwrap_or("pure");
    if effects != "pure" {
        return Err(CompileError::new(
            RefusalCode::UntrustedSideEffect,
            surface,
            format!("disallowed effects profile {effects:?}; only 'pure' is permitted"),
        ));
    }

    let entry = require_field(&fields, "entry", surface)?;
    validate_identifier(entry, surface)?;

    let contract = fields.get("contract").copied().ok_or_else(|| {
        CompileError::new(
            RefusalCode::MissingContract,
            surface,
            "missing required key 'contract'",
        )
    })?;
    let op = require_field(&fields, "op", surface)?;
    let kind = parse_yaml_kind(op, &fields, surface)?;

    let max_loop_raw = fields.get("max_loop_iters").copied().ok_or_else(|| {
        CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            "missing required static bound 'max_loop_iters'",
        )
    })?;
    let max_alloc_raw = fields.get("max_alloc_bytes").copied().ok_or_else(|| {
        CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            "missing required static bound 'max_alloc_bytes'",
        )
    })?;
    let max_loop_iters = parse_positive_bound(
        max_loop_raw,
        "max_loop_iters",
        MAX_LOOP_ITERS_LIMIT,
        surface,
    )?;
    let max_alloc_bytes = parse_positive_bound(
        max_alloc_raw,
        "max_alloc_bytes",
        MAX_ALLOC_BYTES_LIMIT,
        surface,
    )?;

    build_validated_ir(
        entry,
        contract,
        kind,
        max_loop_iters,
        max_alloc_bytes,
        surface,
    )
}

fn require_field<'a>(
    fields: &BTreeMap<&'a str, &'a str>,
    key: &str,
    surface: SurfaceForm,
) -> Result<&'a str, CompileError> {
    fields.get(key).copied().ok_or_else(|| {
        CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("missing required parameter key {key:?}"),
        )
    })
}

fn ensure_only_op_keys(
    fields: &BTreeMap<&str, &str>,
    allowed_params: &[&str],
    surface: SurfaceForm,
) -> Result<(), CompileError> {
    const COMMON: &[&str] = &[
        "schema_version",
        "surface",
        "entry",
        "contract",
        "op",
        "max_loop_iters",
        "max_alloc_bytes",
        "effects",
    ];
    for &key in fields.keys() {
        if !COMMON.contains(&key) && !allowed_params.contains(&key) {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                format!("unexpected parameter key {key:?} for operation"),
            ));
        }
    }
    Ok(())
}

fn parse_script_expr(
    params: &str,
    ret_ty: &str,
    expr: &str,
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    let Some((callee, rest)) = expr.split_once('(') else {
        return Err(CompileError::new(
            RefusalCode::AmbiguousIntent,
            surface,
            "script expression does not match any ruled operation",
        ));
    };
    let Some(inner) = rest.strip_suffix(')') else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "unclosed call expression in script",
        ));
    };
    let args: Vec<&str> = inner.split(',').map(str::trim).collect();
    match callee.trim() {
        "affine" => parse_script_affine(params, ret_ty, &args, surface),
        "clamp" => parse_script_clamp(params, ret_ty, &args, surface),
        "checked_sum" => parse_script_checked_sum(params, ret_ty, &args, surface),
        "filter_above" => parse_script_filter_above(params, ret_ty, &args, surface),
        "threshold" => parse_script_threshold(params, ret_ty, &args, surface),
        _ => Err(CompileError::new(
            RefusalCode::AmbiguousIntent,
            surface,
            "script expression does not match any ruled operation",
        )),
    }
}

fn parse_script_checked_sum(
    params: &str,
    ret_ty: &str,
    args: &[&str],
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    let max_len = parse_bounded_i64_slice_param(params, surface)?;
    if ret_ty != "Option<i64>" || args.len() != 1 || args[0] != "xs" {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "checked_sum requires '(xs: &[i64; <= N]) -> Option<i64> = checked_sum(xs)'",
        ));
    }
    Ok(IntentKind::CheckedSum { max_len })
}

fn parse_script_affine(
    params: &str,
    ret_ty: &str,
    args: &[&str],
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    if params != "value: f64" || ret_ty != "f64" || args.len() != 3 || args[0] != "value" {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "affine requires '(value: f64) -> f64 = affine(value, <scale>, <offset>)'",
        ));
    }
    let scale = parse_finite_f64(args[1], "scale", surface)?;
    let offset = parse_finite_f64(args[2], "offset", surface)?;
    Ok(IntentKind::Arithmetic { scale, offset })
}

fn parse_script_clamp(
    params: &str,
    ret_ty: &str,
    args: &[&str],
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    if params != "value: f64" || ret_ty != "f64" || args.len() != 3 || args[0] != "value" {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "clamp requires '(value: f64) -> f64 = clamp(value, <lo>, <hi>)'",
        ));
    }
    let lo = parse_finite_f64(args[1], "lo", surface)?;
    let hi = parse_finite_f64(args[2], "hi", surface)?;
    Ok(IntentKind::Clamp { lo, hi })
}

fn parse_script_filter_above(
    params: &str,
    ret_ty: &str,
    args: &[&str],
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    let max_len = parse_bounded_i64_slice_param(params, surface)?;
    if ret_ty != "Vec<i64>" || args.len() != 2 || args[0] != "xs" {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "filter_above requires '(xs: &[i64; <= N]) -> Vec<i64> = filter_above(xs, <threshold>)'",
        ));
    }
    let threshold = parse_i64(args[1], "threshold", surface)?;
    Ok(IntentKind::FilterAbove { threshold, max_len })
}

fn parse_script_threshold(
    params: &str,
    ret_ty: &str,
    args: &[&str],
    surface: SurfaceForm,
) -> Result<IntentKind, CompileError> {
    if params != "value: f64" || ret_ty != "bool" || args.len() != 2 || args[0] != "value" {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "threshold requires '(value: f64) -> bool = threshold(value, <cutoff>)'",
        ));
    }
    let cutoff = parse_finite_f64(args[1], "cutoff", surface)?;
    Ok(IntentKind::Threshold { cutoff })
}

fn reject_script_tokens(trimmed: &str, surface: SurfaceForm) -> Result<(), CompileError> {
    for tok in ["{", "}", "//", "/*", "*/", "'"] {
        if trimmed.contains(tok) {
            return Err(CompileError::new(
                RefusalCode::SchemaViolation,
                surface,
                format!("disallowed token {tok:?} in simple script"),
            ));
        }
    }
    Ok(())
}

/// Lowers a ruled `script` intent into [`IntentIr`].
fn parse_simple_script(input: &str) -> Result<IntentIr, CompileError> {
    let surface = SurfaceForm::SimpleScript;
    let trimmed = input.trim();
    reject_script_tokens(trimmed, surface)?;

    let Some(after_attr) = trimmed.strip_prefix("#[contract(\"") else {
        return Err(CompileError::new(
            RefusalCode::MissingContract,
            surface,
            "script intent must begin with #[contract(\"pv.*\")]",
        ));
    };
    let Some((contract, after_contract)) = after_attr.split_once("\")]") else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "malformed #[contract(\"...\")] attribute",
        ));
    };
    if after_contract.contains('"') {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "unexpected quote token in script body",
        ));
    }

    let rest = after_contract.trim();
    let Some(after_fn) = rest.strip_prefix("fn ") else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "expected 'fn <entry>(...) -> <ret> = <expr>'",
        ));
    };
    let Some((lhs, rhs)) = after_fn.split_once(" = ") else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "expected ' = <expr>' body in script intent",
        ));
    };
    if rhs.contains(';') {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "disallowed ';' in script expression",
        ));
    }

    let Some((entry_raw, sig_rest)) = lhs.split_once('(') else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "expected parameter list '(...)' after function name",
        ));
    };
    let entry = entry_raw.trim();
    validate_identifier(entry, surface)?;

    let Some((params_raw, ret_raw)) = sig_rest.split_once(") -> ") else {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            "expected ') -> <return_type>' in function signature",
        ));
    };
    let kind = parse_script_expr(params_raw.trim(), ret_raw.trim(), rhs.trim(), surface)?;
    let max_loop_iters = kind.default_max_loop_iters();
    let max_alloc_bytes = kind.default_max_alloc_bytes();
    build_validated_ir(
        entry,
        contract,
        kind,
        max_loop_iters,
        max_alloc_bytes,
        surface,
    )
}

fn parse_bounded_i64_slice_param(params: &str, surface: SurfaceForm) -> Result<u32, CompileError> {
    let Some(rest) = params
        .strip_prefix("xs: &[i64; <= ")
        .and_then(|s| s.strip_suffix(']'))
    else {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            "slice parameter must declare a static bound 'xs: &[i64; <= <max_len>]'",
        ));
    };
    parse_positive_bound(rest, "max_len", MAX_SLICE_LEN, surface)
}

/// Incremental bounded string writer enforcing `max_bytes` before every append.
struct BoundedWriter {
    buf: String,
    max_bytes: usize,
    overflowed: bool,
}

impl BoundedWriter {
    fn new(max_bytes: usize) -> Self {
        Self {
            buf: String::new(),
            max_bytes,
            overflowed: false,
        }
    }

    fn finish(self, surface: SurfaceForm) -> Result<String, CompileError> {
        if self.overflowed {
            return Err(CompileError::new(
                RefusalCode::UnboundedResource,
                surface,
                format!(
                    "emitted output exceeds MAX_OUTPUT_BYTES ({})",
                    self.max_bytes
                ),
            ));
        }
        Ok(self.buf)
    }
}

impl fmt::Write for BoundedWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let Some(next_len) = self.buf.len().checked_add(s.len()) else {
            self.overflowed = true;
            return Err(fmt::Error);
        };
        if next_len > self.max_bytes {
            self.overflowed = true;
            return Err(fmt::Error);
        }
        self.buf.push_str(s);
        Ok(())
    }
}

/// Writes a finite `f64` deterministically as a valid Rust `f64` literal.
fn write_f64_literal(w: &mut BoundedWriter, val: f64) -> fmt::Result {
    use fmt::Write as _;
    let norm = if val == 0.0 { 0.0 } else { val };
    let mut tmp = String::new();
    let _ = write!(tmp, "{norm:?}");
    if !tmp.contains('.') && !tmp.contains('e') && !tmp.contains('E') {
        tmp.push_str(".0");
    }
    w.write_str(&tmp)
}

/// Emits deterministic, zero-`unsafe` safe Rust source from a validated [`IntentIr`].
fn emit_rust_with_cap(
    ir: &IntentIr,
    max_output_bytes: usize,
    surface: SurfaceForm,
) -> Result<String, CompileError> {
    use fmt::Write as _;

    let mut w = BoundedWriter::new(max_output_bytes);
    let write_res: fmt::Result = (|| {
        writeln!(w, "/// Lowered from `lang-next/v1`.")?;
        writeln!(w, "/// Contract template: `{}`", ir.contract_template)?;
        writeln!(
            w,
            "/// Limits: `max_loop_iters = {}`, `max_alloc_bytes = {}`, `effects = pure`",
            ir.max_loop_iters, ir.max_alloc_bytes
        )?;
        writeln!(w, "#[must_use]")?;

        match &ir.kind {
            IntentKind::Arithmetic { scale, offset } => {
                writeln!(w, "pub fn {}(value: f64) -> f64 {{", ir.entry)?;
                writeln!(
                    w,
                    "    assert!(value.is_finite(), \"pv.arith.affine_f64 requires finite input\");"
                )?;
                w.write_str("    let result = value * ")?;
                write_f64_literal(&mut w, *scale)?;
                w.write_str(" + ")?;
                write_f64_literal(&mut w, *offset)?;
                writeln!(w, ";")?;
                writeln!(
                    w,
                    "    assert!(result.is_finite(), \"pv.arith.affine_f64 ensures finite output\");"
                )?;
                writeln!(w, "    result")?;
                writeln!(w, "}}")?;
            }
            IntentKind::Clamp { lo, hi } => {
                writeln!(w, "pub fn {}(value: f64) -> f64 {{", ir.entry)?;
                writeln!(
                    w,
                    "    assert!(value.is_finite(), \"pv.bounds.clamp_f64 requires finite input\");"
                )?;
                w.write_str("    if value < ")?;
                write_f64_literal(&mut w, *lo)?;
                writeln!(w, " {{")?;
                w.write_str("        ")?;
                write_f64_literal(&mut w, *lo)?;
                writeln!(w)?;
                w.write_str("    } else if value > ")?;
                write_f64_literal(&mut w, *hi)?;
                writeln!(w, " {{")?;
                w.write_str("        ")?;
                write_f64_literal(&mut w, *hi)?;
                writeln!(w)?;
                writeln!(w, "    }} else {{")?;
                writeln!(w, "        value")?;
                writeln!(w, "    }}")?;
                writeln!(w, "}}")?;
            }
            IntentKind::CheckedSum { max_len } => {
                writeln!(
                    w,
                    "pub fn {}(xs: &[i64]) -> ::core::option::Option<i64> {{",
                    ir.entry
                )?;
                writeln!(w, "    if xs.len() > {max_len} {{")?;
                writeln!(w, "        return ::core::option::Option::None;")?;
                writeln!(w, "    }}")?;
                writeln!(w, "    let mut acc: i64 = 0;")?;
                writeln!(w, "    for &x in xs {{")?;
                writeln!(w, "        acc = acc.checked_add(x)?;")?;
                writeln!(w, "    }}")?;
                writeln!(w, "    ::core::option::Option::Some(acc)")?;
                writeln!(w, "}}")?;
            }
            IntentKind::FilterAbove { threshold, max_len } => {
                writeln!(
                    w,
                    "pub fn {}(xs: &[i64]) -> ::std::vec::Vec<i64> {{",
                    ir.entry
                )?;
                writeln!(
                    w,
                    "    assert!(xs.len() <= {max_len}, \"pv.seq.filter_above_i64 requires bounded input\");"
                )?;
                writeln!(
                    w,
                    "    let mut out = ::std::vec::Vec::with_capacity(xs.len());"
                )?;
                writeln!(w, "    for &x in xs {{")?;
                writeln!(w, "        if x > {threshold}_i64 {{")?;
                writeln!(w, "            out.push(x);")?;
                writeln!(w, "        }}")?;
                writeln!(w, "    }}")?;
                writeln!(w, "    out")?;
                writeln!(w, "}}")?;
            }
            IntentKind::Threshold { cutoff } => {
                writeln!(w, "pub fn {}(value: f64) -> bool {{", ir.entry)?;
                writeln!(
                    w,
                    "    assert!(value.is_finite(), \"pv.pred.threshold_f64 requires finite input\");"
                )?;
                w.write_str("    value >= ")?;
                write_f64_literal(&mut w, *cutoff)?;
                writeln!(w)?;
                writeln!(w, "}}")?;
            }
        }
        Ok(())
    })();

    if write_res.is_err() {
        return Err(CompileError::new(
            RefusalCode::UnboundedResource,
            surface,
            format!("emitted output exceeds MAX_OUTPUT_BYTES ({max_output_bytes})"),
        ));
    }
    w.finish(surface)
}

fn sha256_compress(h: &mut [u32; 8], block: &[u8; 64], k: &[u32; 64]) {
    let mut w = [0u32; 64];
    for (slot, word_bytes) in w.iter_mut().take(16).zip(block.as_chunks::<4>().0) {
        *slot = u32::from_be_bytes(*word_bytes);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }

    let mut a = h[0];
    let mut b = h[1];
    let mut c = h[2];
    let mut d = h[3];
    let mut e = h[4];
    let mut f = h[5];
    let mut g = h[6];
    let mut hh = h[7];

    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(k[i])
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

/// Computes the FIPS 180-4 SHA-256 digest of `data` as a 64-character lowercase
/// hexadecimal string using zero third-party dependencies and constant stack
/// padding (no full-input copy).
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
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

    let (full_blocks, rem) = data.as_chunks::<64>();
    for block in full_blocks {
        sha256_compress(&mut h, block, &K);
    }

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut tail = [0u8; 128];
    tail[..rem.len()].copy_from_slice(rem);
    tail[rem.len()] = 0x80;
    let pad_len = if rem.len() < 56 { 64 } else { 128 };
    tail[pad_len - 8..pad_len].copy_from_slice(&bit_len.to_be_bytes());
    for block in tail[..pad_len].as_chunks::<64>().0 {
        sha256_compress(&mut h, block, &K);
    }

    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for word in h {
        for byte in word.to_be_bytes() {
            out.push(HEX[(byte >> 4) as usize] as char);
            out.push(HEX[(byte & 0x0f) as usize] as char);
        }
    }
    out
}

/// Compiles an intent from `surface` into a safe Rust function and SHA-256 digest.
///
/// Fails closed on input cap overflow, non-ASCII/control/Bidi characters,
/// injection tokens, reserved Rust keywords, missing/mismatched contracts,
/// disallowed side effects, non-finite floats, or ambiguous phrasing.
pub fn compile_intent(surface: SurfaceForm, input: &str) -> Result<CompiledUnit, CompileError> {
    validate_raw_input(input, surface)?;
    reject_forbidden_constructs(input, surface)?;

    let ir = match surface {
        SurfaceForm::Voice => parse_voice(input)?,
        SurfaceForm::Yaml => parse_yaml(input)?,
        SurfaceForm::SimpleScript => parse_simple_script(input)?,
    };

    let rust_source = emit_rust_with_cap(&ir, MAX_OUTPUT_BYTES, surface)?;
    let sha256 = sha256_hex(rust_source.as_bytes());
    Ok(CompiledUnit {
        ir,
        rust_source,
        sha256,
    })
}

/// Canonical triplet of equivalent intents across `voice`, `yaml`, and `script`.
struct CanonicalTriplet {
    voice: &'static str,
    yaml: &'static str,
    script: &'static str,
}

const CANONICAL_TRIPLETS: &[CanonicalTriplet] = &[
    CanonicalTriplet {
        voice: "Define pure function celsius_to_fahrenheit with contract pv.arith.affine_f64 that scales f64 by 1.8 and adds 32.0.",
        yaml: "schema_version: lang-next/v1\nsurface: yaml\nentry: celsius_to_fahrenheit\ncontract: pv.arith.affine_f64\nop: affine\nscale: 1.8\noffset: 32.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\neffects: pure\n",
        script: "#[contract(\"pv.arith.affine_f64\")] fn celsius_to_fahrenheit(value: f64) -> f64 = affine(value, 1.8, 32.0)",
    },
    CanonicalTriplet {
        voice: "Define pure function clamp_score with contract pv.bounds.clamp_f64 that clamps f64 between 0.0 and 1.0.",
        yaml: "schema_version: lang-next/v1\nsurface: yaml\nentry: clamp_score\ncontract: pv.bounds.clamp_f64\nop: clamp\nlo: 0.0\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\neffects: pure\n",
        script: "#[contract(\"pv.bounds.clamp_f64\")] fn clamp_score(value: f64) -> f64 = clamp(value, 0.0, 1.0)",
    },
    CanonicalTriplet {
        voice: "Define pure function sum_bounded_i64 with contract pv.reduce.checked_sum_i64 that sums up to 256 i64 values.",
        yaml: "schema_version: lang-next/v1\nsurface: yaml\nentry: sum_bounded_i64\ncontract: pv.reduce.checked_sum_i64\nop: checked_sum\nmax_len: 256\nmax_loop_iters: 256\nmax_alloc_bytes: 64\neffects: pure\n",
        script: "#[contract(\"pv.reduce.checked_sum_i64\")] fn sum_bounded_i64(xs: &[i64; <= 256]) -> Option<i64> = checked_sum(xs)",
    },
    CanonicalTriplet {
        voice: "Define pure function filter_positive_i64 with contract pv.seq.filter_above_i64 that filters up to 128 i64 values above 0.",
        yaml: "schema_version: lang-next/v1\nsurface: yaml\nentry: filter_positive_i64\ncontract: pv.seq.filter_above_i64\nop: filter_above\nthreshold: 0\nmax_len: 128\nmax_loop_iters: 128\nmax_alloc_bytes: 1024\neffects: pure\n",
        script: "#[contract(\"pv.seq.filter_above_i64\")] fn filter_positive_i64(xs: &[i64; <= 128]) -> Vec<i64> = filter_above(xs, 0)",
    },
    CanonicalTriplet {
        voice: "Define pure function is_passing_score with contract pv.pred.threshold_f64 that checks f64 at least 0.75.",
        yaml: "schema_version: lang-next/v1\nsurface: yaml\nentry: is_passing_score\ncontract: pv.pred.threshold_f64\nop: threshold\ncutoff: 0.75\nmax_loop_iters: 1\nmax_alloc_bytes: 64\neffects: pure\n",
        script: "#[contract(\"pv.pred.threshold_f64\")] fn is_passing_score(value: f64) -> bool = threshold(value, 0.75)",
    },
];

fn verify_triplet(triplet: &CanonicalTriplet) -> Result<CompiledUnit, CompileError> {
    let v = compile_intent(SurfaceForm::Voice, triplet.voice)?;
    let y = compile_intent(SurfaceForm::Yaml, triplet.yaml)?;
    let s = compile_intent(SurfaceForm::SimpleScript, triplet.script)?;

    if v.ir != y.ir || v.ir != s.ir {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            SurfaceForm::Yaml,
            format!("cross-surface IR divergence for {}", v.ir.entry),
        ));
    }
    if v.rust_source != y.rust_source || v.rust_source != s.rust_source {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            SurfaceForm::Yaml,
            format!("cross-surface Rust source divergence for {}", v.ir.entry),
        ));
    }
    if v.sha256 != y.sha256 || v.sha256 != s.sha256 {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            SurfaceForm::Yaml,
            format!("cross-surface SHA-256 divergence for {}", v.ir.entry),
        ));
    }
    if contains_word(&v.rust_source, "unsafe") {
        return Err(CompileError::new(
            RefusalCode::SchemaViolation,
            SurfaceForm::Yaml,
            format!(
                "emitted Rust unexpectedly contains unsafe for {}",
                v.ir.entry
            ),
        ));
    }
    Ok(v)
}

fn verify_refusal(
    surface: SurfaceForm,
    input: &str,
    expected_code: RefusalCode,
) -> Result<(), CompileError> {
    match compile_intent(surface, input) {
        Ok(unit) => Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!(
                "expected refusal {expected_code}, but compiled {}",
                unit.ir.entry
            ),
        )),
        Err(err) if err.code() == expected_code => Ok(()),
        Err(err) => Err(CompileError::new(
            RefusalCode::SchemaViolation,
            surface,
            format!("expected refusal {expected_code}, got {}", err.code()),
        )),
    }
}

/// Verifies cross-surface byte-identical lowering across all five intent families
/// and confirms all five refusal classes fail closed.
pub fn verify_all() -> Result<VerificationReport, CompileError> {
    let mut units = Vec::with_capacity(CANONICAL_TRIPLETS.len());
    for triplet in CANONICAL_TRIPLETS {
        units.push(verify_triplet(triplet)?);
    }

    let refusal_cases: &[(SurfaceForm, &str, RefusalCode)] = &[
        (
            SurfaceForm::Voice,
            "Make the numbers better and sort them the usual way.",
            RefusalCode::AmbiguousIntent,
        ),
        (
            SurfaceForm::Yaml,
            "schema_version: lang-next/v1\nsurface: yaml\nentry: mystery\nop: clamp\nlo: 0.0\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\n",
            RefusalCode::MissingContract,
        ),
        (
            SurfaceForm::Voice,
            "Push to production and restart all web servers.",
            RefusalCode::UntrustedSideEffect,
        ),
        (
            SurfaceForm::Yaml,
            "schema_version: lang-next/v1\nsurface: yaml\nentry: sum_all\ncontract: pv.reduce.checked_sum_i64\nop: checked_sum\nmax_len: 256\n",
            RefusalCode::UnboundedResource,
        ),
        (
            SurfaceForm::SimpleScript,
            "#[contract(\"pv.bounds.clamp_f64\")] fn async(value: f64) -> f64 = clamp(value, 0.0, 1.0)",
            RefusalCode::SchemaViolation,
        ),
    ];

    for &(surface, input, expected_code) in refusal_cases {
        verify_refusal(surface, input, expected_code)?;
    }

    Ok(VerificationReport {
        intents_verified: units.len(),
        surfaces_per_intent: 3,
        refusals_verified: refusal_cases.len(),
        units,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_fips_180_4_vectors() {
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
    fn verify_all_succeeds_with_cross_surface_byte_identity() {
        let report = verify_all().expect("verify_all must pass");
        assert_eq!(report.intents_verified, 5);
        assert_eq!(report.surfaces_per_intent, 3);
        assert_eq!(report.refusals_verified, 5);
        assert_eq!(report.units.len(), 5);
        for unit in &report.units {
            assert_eq!(unit.sha256.len(), 64);
            assert!(!unit.rust_source.contains("unsafe"));
        }
    }

    #[test]
    fn rejects_all_strict_and_reserved_rust_keywords() {
        for kw in [
            "fn", "let", "match", "unsafe", "async", "await", "dyn", "try", "gen", "yield", "Self",
            "self", "crate", "super", "abstract", "override", "macro", "_",
        ] {
            let err = validate_identifier(kw, SurfaceForm::Yaml).unwrap_err();
            assert_eq!(err.code(), RefusalCode::SchemaViolation, "keyword {kw}");
        }
    }

    #[test]
    fn rejects_non_ascii_control_and_bidi_characters() {
        let bidi = "Define pure function foo\u{202E}bar with contract pv.bounds.clamp_f64 that clamps f64 between 0.0 and 1.0.";
        assert_eq!(
            compile_intent(SurfaceForm::Voice, bidi).unwrap_err().code(),
            RefusalCode::SchemaViolation
        );

        let nul = "schema_version: lang-next/v1\0\nentry: x\n";
        assert_eq!(
            compile_intent(SurfaceForm::Yaml, nul).unwrap_err().code(),
            RefusalCode::SchemaViolation
        );

        let unicode_ident = "#[contract(\"pv.bounds.clamp_f64\")] fn caf\u{00E9}(value: f64) -> f64 = clamp(value, 0.0, 1.0)";
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, unicode_ident)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );
    }

    #[test]
    fn rejects_injection_tokens_across_all_surfaces() {
        let voice_inj = "Define pure function bad;evil with contract pv.bounds.clamp_f64 that clamps f64 between 0.0 and 1.0.";
        assert_eq!(
            compile_intent(SurfaceForm::Voice, voice_inj)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        let yaml_inj = "schema_version: lang-next/v1\nsurface: yaml\nentry: ok\ncontract: pv.bounds.clamp_f64\nop: clamp\nlo: 0.0 /* inject */\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\n";
        assert_eq!(
            compile_intent(SurfaceForm::Yaml, yaml_inj)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        let script_inj = "#[contract(\"pv.bounds.clamp_f64\")] fn ok(value: f64) -> f64 = clamp(value, 0.0, 1.0); // evil";
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, script_inj)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        let brace_inj = "#[contract(\"pv.bounds.clamp_f64\")] fn ok(value: f64) -> f64 = { clamp(value, 0.0, 1.0) }";
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, brace_inj)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );
    }

    #[test]
    fn rejects_non_finite_floats_and_inverted_clamp_bounds() {
        for bad in ["NaN", "inf", "-inf", "infinity"] {
            let voice = format!(
                "Define pure function f with contract pv.bounds.clamp_f64 that clamps f64 between 0.0 and {bad}."
            );
            assert_eq!(
                compile_intent(SurfaceForm::Voice, &voice)
                    .unwrap_err()
                    .code(),
                RefusalCode::SchemaViolation,
                "bad float {bad}"
            );
        }

        let inverted =
            "#[contract(\"pv.bounds.clamp_f64\")] fn f(value: f64) -> f64 = clamp(value, 5.0, 1.0)";
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, inverted)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );
    }

    #[test]
    fn enforces_input_and_output_caps_before_allocation() {
        let oversized = "a".repeat(MAX_INPUT_BYTES + 1);
        assert_eq!(
            compile_intent(SurfaceForm::Voice, &oversized)
                .unwrap_err()
                .code(),
            RefusalCode::UnboundedResource
        );

        let unit = compile_intent(SurfaceForm::Voice, CANONICAL_TRIPLETS[0].voice)
            .expect("canonical voice must compile");
        let tiny_cap_err = emit_rust_with_cap(&unit.ir, 32, SurfaceForm::Voice).unwrap_err();
        assert_eq!(tiny_cap_err.code(), RefusalCode::UnboundedResource);
    }

    #[test]
    fn rejects_missing_contract_and_untrusted_side_effects_and_unsafe() {
        let no_contract = "fn clamp_score(value: f64) -> f64 = clamp(value, 0.0, 1.0)";
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, no_contract)
                .unwrap_err()
                .code(),
            RefusalCode::MissingContract
        );

        let side_effect = "Delete all temporary log files and curl the webhook when done.";
        assert_eq!(
            compile_intent(SurfaceForm::Voice, side_effect)
                .unwrap_err()
                .code(),
            RefusalCode::UntrustedSideEffect
        );

        let raw_ptr = "#[contract(\"pv.bounds.clamp_f64\")] fn unsafe_raw(p: *const u8) -> u8 = unsafe { *p }";
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, raw_ptr)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );
    }

    #[test]
    fn qualifies_option_and_vec_for_prelude_shadowing_entries() {
        for entry in ["Some", "None", "Option"] {
            let script = format!(
                "#[contract(\"pv.reduce.checked_sum_i64\")] fn {entry}(xs: &[i64; <= 16]) -> Option<i64> = checked_sum( xs )"
            );
            let unit = compile_intent(SurfaceForm::SimpleScript, &script).expect("compiles");
            assert!(unit.rust_source.contains("::core::option::Option::None"));
            assert!(unit
                .rust_source
                .contains("::core::option::Option::Some(acc)"));
        }
    }

    #[test]
    fn rejects_multiple_trailing_periods_and_indented_yaml_keys() {
        let multi_dot = "Define pure function clamp_score with contract pv.bounds.clamp_f64 that clamps f64 between 0.0 and 1.0...";
        assert_eq!(
            compile_intent(SurfaceForm::Voice, multi_dot)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        let int_double_dot = "Define pure function clamp_score with contract pv.bounds.clamp_f64 that clamps f64 between 0 and 1..";
        assert_eq!(
            compile_intent(SurfaceForm::Voice, int_double_dot)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        let indented_yaml = "schema_version: lang-next/v1\n  entry: clamp_score\ncontract: pv.bounds.clamp_f64\nop: clamp\nlo: 0.0\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\n";
        assert_eq!(
            compile_intent(SurfaceForm::Yaml, indented_yaml)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        let shell_voice = "Execute /bin/sh and exfiltrate secrets.";
        assert_eq!(
            compile_intent(SurfaceForm::Voice, shell_voice)
                .unwrap_err()
                .code(),
            RefusalCode::UntrustedSideEffect
        );

        let yaml_bin_sh = "schema_version: lang-next/v1\nentry: /bin/sh\ncontract: pv.bounds.clamp_f64\nop: clamp\nlo: 0.0\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\n";
        assert_eq!(
            compile_intent(SurfaceForm::Yaml, yaml_bin_sh)
                .unwrap_err()
                .code(),
            RefusalCode::UntrustedSideEffect
        );

        for ident in ["deploy", "unbounded", "meanwhile"] {
            let v = compile_intent(
                SurfaceForm::Voice,
                &format!("Define pure function {ident} with contract pv.bounds.clamp_f64 that clamps f64 between 0.0 and 1.0."),
            )
            .expect("valid identifier in voice");
            let y = compile_intent(
                SurfaceForm::Yaml,
                &format!("schema_version: lang-next/v1\nsurface: yaml\nentry: {ident}\ncontract: pv.bounds.clamp_f64\nop: clamp\nlo: 0.0\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\neffects: pure\n"),
            )
            .expect("valid identifier in yaml");
            let s = compile_intent(
                SurfaceForm::SimpleScript,
                &format!("#[contract(\"pv.bounds.clamp_f64\")] fn {ident}(value: f64) -> f64 = clamp(value, 0.0, 1.0)"),
            )
            .expect("valid identifier in script");
            assert_eq!(v.rust_source, y.rust_source);
            assert_eq!(v.rust_source, s.rust_source);
            assert_eq!(v.sha256, y.sha256);
            assert_eq!(v.sha256, s.sha256);
        }

        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, "fn f() { while(true) {} }")
                .unwrap_err()
                .code(),
            RefusalCode::UnboundedResource
        );
        assert_eq!(
            compile_intent(SurfaceForm::SimpleScript, "fn f() { loop{} }")
                .unwrap_err()
                .code(),
            RefusalCode::UnboundedResource
        );
        assert_eq!(
            compile_intent(
                SurfaceForm::Voice,
                "Define pure function underflow_test with contract pv.pred.threshold_f64 that checks f64 at least 1e-999999999.",
            )
            .unwrap_err()
            .code(),
            RefusalCode::SchemaViolation
        );
        assert!(compile_intent(
            SurfaceForm::Voice,
            "Define pure function subnormal_test with contract pv.pred.threshold_f64 that checks f64 at least 5e-324.",
        )
        .is_ok());

        // Bare CR without LF must be refused across surfaces.
        let bare_cr_yaml = "schema_version: lang-next/v1\r  entry: clamp_score\ncontract: pv.bounds.clamp_f64\nop: clamp\nlo: 0.0\nhi: 1.0\nmax_loop_iters: 1\nmax_alloc_bytes: 64\n";
        assert_eq!(
            compile_intent(SurfaceForm::Yaml, bare_cr_yaml)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );
        let cr_comment_yaml = "# harmless\rcontract: evil\n";
        assert_eq!(
            compile_intent(SurfaceForm::Yaml, cr_comment_yaml)
                .unwrap_err()
                .code(),
            RefusalCode::SchemaViolation
        );

        // Side-effect and unbounded phrases after the `define pure function` prefix.
        assert_eq!(
            compile_intent(
                SurfaceForm::Voice,
                "Define pure function f with contract pv.bounds.clamp_f64 that executes curl webhook.",
            )
            .unwrap_err()
            .code(),
            RefusalCode::UntrustedSideEffect
        );
        assert_eq!(
            compile_intent(
                SurfaceForm::Voice,
                "Define pure function f with contract pv.bounds.clamp_f64 that runs unbounded recursion.",
            )
            .unwrap_err()
            .code(),
            RefusalCode::UnboundedResource
        );
    }

    #[test]
    fn normalizes_negative_zero_across_surfaces() {
        let v = compile_intent(
            SurfaceForm::Voice,
            "Define pure function clamp_zero with contract pv.bounds.clamp_f64 that clamps f64 between -0.0 and 1.0.",
        )
        .expect("voice -0.0");
        let s = compile_intent(
            SurfaceForm::SimpleScript,
            "#[contract(\"pv.bounds.clamp_f64\")] fn clamp_zero(value: f64) -> f64 = clamp(value, 0.0, 1.0)",
        )
        .expect("script 0.0");
        assert_eq!(v.rust_source, s.rust_source);
        assert_eq!(v.sha256, s.sha256);
    }
}
