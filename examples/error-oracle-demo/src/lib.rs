//! Deterministic pure-Rust compiler diagnostic classifier and fix-hint
//! recommender for Ruchy 5.0 (issue #164).
//!
//! Provides:
//! - 8 concrete [`DiagnosticClass`] variants with actionable fix hints.
//! - Linear-time feature extraction ([`extract_features`]) with strict input
//!   validation against empty, oversized, control, and Bidi inputs.
//! - Pure-Rust CART decision trees and forest ensemble ([`ErrorOracleForest`])
//!   with strict pre-allocation `MAX_NODES_PER_TREE` enforcement, 1-ULP `f32`
//!   midpoint clamping, and deterministic tie-breaking.
//! - Stratified `k`-fold cross-validation ([`evaluate_kfold`]) validating all
//!   samples before partitioning and assigning folds via global per-class
//!   round-robin.
//! - Bounded RFC 8259 JSON advice and report rendering with full C0/DEL/C1/
//!   LS/PS/Bidi escaping and incremental `MAX_REPORT_BYTES` enforcement.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::fmt;

/// Total number of supported compiler diagnostic classes.
pub const NUM_CLASSES: usize = 8;

/// Number of deterministic features extracted per diagnostic message.
pub const NUM_FEATURES: usize = 24;

/// Maximum permitted UTF-8 byte length for a single diagnostic message.
pub const MAX_INPUT_BYTES: usize = 4_096;

/// Hard upper bound on nodes per CART decision tree.
pub const MAX_NODES_PER_TREE: usize = 63;

/// Hard upper bound on trees in an [`ErrorOracleForest`].
pub const MAX_TREES: usize = 32;

/// Hard upper bound on decision tree depth.
pub const MAX_TREE_DEPTH: usize = 10;

/// Maximum permitted UTF-8 byte length for rendered JSON advice or reports.
pub const MAX_REPORT_BYTES: usize = 65_536;

/// Minimum required 5-fold cross-validation accuracy for built-in verification.
pub const MIN_VERIFY_ACCURACY: f64 = 0.95;

/// Compiler diagnostic category predicted by the error oracle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DiagnosticClass {
    /// Lexical or grammatical syntax error during parsing.
    ParseSyntax,
    /// Incompatible static types in an expression, binding, or signature.
    TypeMismatch,
    /// Disallowed side effect or missing capability in a restricted context.
    EffectViolation,
    /// Failed formal verification contract, invariant, or proof obligation.
    VerificationObligation,
    /// Ownership, move, aliasing, or lifetime violation.
    BorrowOwnership,
    /// Reference to an undeclared or out-of-scope symbol.
    UndefinedSymbol,
    /// Wrong number of arguments supplied to a function or constructor.
    ArityMismatch,
    /// Match expression missing one or more required patterns or variants.
    NonExhaustiveMatch,
}

impl DiagnosticClass {
    /// All diagnostic classes in canonical index order.
    pub const ALL: [Self; NUM_CLASSES] = [
        Self::ParseSyntax,
        Self::TypeMismatch,
        Self::EffectViolation,
        Self::VerificationObligation,
        Self::BorrowOwnership,
        Self::UndefinedSymbol,
        Self::ArityMismatch,
        Self::NonExhaustiveMatch,
    ];

    /// Returns the canonical zero-based class index (`0..NUM_CLASSES`).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::ParseSyntax => 0,
            Self::TypeMismatch => 1,
            Self::EffectViolation => 2,
            Self::VerificationObligation => 3,
            Self::BorrowOwnership => 4,
            Self::UndefinedSymbol => 5,
            Self::ArityMismatch => 6,
            Self::NonExhaustiveMatch => 7,
        }
    }

    /// Converts a canonical zero-based index into a [`DiagnosticClass`].
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::ParseSyntax),
            1 => Some(Self::TypeMismatch),
            2 => Some(Self::EffectViolation),
            3 => Some(Self::VerificationObligation),
            4 => Some(Self::BorrowOwnership),
            5 => Some(Self::UndefinedSymbol),
            6 => Some(Self::ArityMismatch),
            7 => Some(Self::NonExhaustiveMatch),
            _ => None,
        }
    }

    /// Returns the stable machine-readable identifier for this class.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ParseSyntax => "parse_syntax",
            Self::TypeMismatch => "type_mismatch",
            Self::EffectViolation => "effect_violation",
            Self::VerificationObligation => "verification_obligation",
            Self::BorrowOwnership => "borrow_ownership",
            Self::UndefinedSymbol => "undefined_symbol",
            Self::ArityMismatch => "arity_mismatch",
            Self::NonExhaustiveMatch => "non_exhaustive_match",
        }
    }

    /// Returns a concise, actionable fix hint for diagnostics in this class.
    #[must_use]
    pub const fn fix_hint(self) -> &'static str {
        match self {
            Self::ParseSyntax => {
                "Check delimiter balance, statement terminators, and token ordering near the reported span."
            }
            Self::TypeMismatch => {
                "Align operand or return types with an explicit annotation or safe conversion."
            }
            Self::EffectViolation => {
                "Declare the required effect capability on the enclosing function or move I/O out of pure code."
            }
            Self::VerificationObligation => {
                "Strengthen preconditions, add a loop invariant, or discharge the proof obligation explicitly."
            }
            Self::BorrowOwnership => {
                "Shorten overlapping borrows, clone explicitly where needed, or restructure value ownership."
            }
            Self::UndefinedSymbol => {
                "Import the missing symbol, check identifier spelling, or bring the binding into scope."
            }
            Self::ArityMismatch => {
                "Match the call-site argument count to the target function or constructor parameter list."
            }
            Self::NonExhaustiveMatch => {
                "Add arms for all uncovered enum variants or handle remaining cases with an explicit wildcard."
            }
        }
    }
}

/// Errors returned by feature extraction, model training, CV evaluation, or JSON rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OracleError {
    /// Input diagnostic message is empty or contains only whitespace.
    EmptyInput,
    /// Input diagnostic message exceeds [`MAX_INPUT_BYTES`].
    InputTooLong {
        /// Actual UTF-8 byte length of the input.
        len: usize,
        /// Maximum allowed UTF-8 byte length.
        max: usize,
    },
    /// Input contains a forbidden control, separator, format, or Bidi character.
    InvalidCharacter {
        /// Unicode scalar value of the offending character.
        code_point: u32,
    },
    /// Dataset is empty or violates structural requirements.
    InvalidDataset {
        /// Human-readable explanation of the dataset violation.
        reason: &'static str,
    },
    /// Model or cross-validation configuration is out of bounds.
    InvalidConfig {
        /// Human-readable explanation of the configuration violation.
        reason: &'static str,
    },
    /// Feature vector contains a non-finite (`NaN` or infinite) value.
    NonFiniteFeature {
        /// Zero-based index of the non-finite feature.
        index: usize,
    },
    /// Rendered JSON payload would exceed the configured byte limit.
    ReportTooLarge {
        /// Maximum allowed UTF-8 byte length.
        limit: usize,
    },
}

impl fmt::Display for OracleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => {
                write!(f, "diagnostic message must not be empty or whitespace-only")
            }
            Self::InputTooLong { len, max } => {
                write!(
                    f,
                    "diagnostic message length {len} exceeds maximum {max} bytes"
                )
            }
            Self::InvalidCharacter { code_point } => {
                write!(f, "forbidden control or Bidi character U+{code_point:04X}")
            }
            Self::InvalidDataset { reason } => write!(f, "invalid dataset: {reason}"),
            Self::InvalidConfig { reason } => write!(f, "invalid config: {reason}"),
            Self::NonFiniteFeature { index } => {
                write!(f, "non-finite feature value at index {index}")
            }
            Self::ReportTooLarge { limit } => {
                write!(f, "rendered JSON report exceeds {limit}-byte limit")
            }
        }
    }
}

impl std::error::Error for OracleError {}

/// A labeled compiler diagnostic sample for training or evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    /// Raw compiler diagnostic message text.
    pub message: String,
    /// Ground-truth diagnostic class.
    pub label: DiagnosticClass,
}

impl Sample {
    /// Constructs a new labeled [`Sample`].
    #[must_use]
    pub fn new(message: impl Into<String>, label: DiagnosticClass) -> Self {
        Self {
            message: message.into(),
            label,
        }
    }
}

/// Configuration for training an [`ErrorOracleForest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForestConfig {
    /// Number of CART trees in the ensemble (`1..=MAX_TREES`).
    pub num_trees: usize,
    /// Maximum depth of each decision tree (`1..=MAX_TREE_DEPTH`).
    pub max_depth: usize,
    /// Minimum number of samples required in each leaf (`>= 1`).
    pub min_samples_leaf: usize,
    /// Maximum total nodes allowed in each tree (`1..=MAX_NODES_PER_TREE`).
    pub max_nodes_per_tree: usize,
    /// Deterministic PRNG seed for bootstrap and feature subsampling.
    pub seed: u64,
}

impl Default for ForestConfig {
    fn default() -> Self {
        Self {
            num_trees: 21,
            max_depth: 8,
            min_samples_leaf: 1,
            max_nodes_per_tree: MAX_NODES_PER_TREE,
            seed: 0x5255_4348_5935_0164,
        }
    }
}

impl ForestConfig {
    /// Validates all configuration bounds.
    pub fn validate(&self) -> Result<(), OracleError> {
        if self.num_trees == 0 || self.num_trees > MAX_TREES {
            return Err(OracleError::InvalidConfig {
                reason: "num_trees must be in 1..=MAX_TREES",
            });
        }
        if self.max_depth == 0 || self.max_depth > MAX_TREE_DEPTH {
            return Err(OracleError::InvalidConfig {
                reason: "max_depth must be in 1..=MAX_TREE_DEPTH",
            });
        }
        if self.min_samples_leaf == 0 {
            return Err(OracleError::InvalidConfig {
                reason: "min_samples_leaf must be at least 1",
            });
        }
        if self.max_nodes_per_tree == 0 || self.max_nodes_per_tree > MAX_NODES_PER_TREE {
            return Err(OracleError::InvalidConfig {
                reason: "max_nodes_per_tree must be in 1..=MAX_NODES_PER_TREE",
            });
        }
        Ok(())
    }
}

/// Prediction output with confidence and actionable fix hint for a diagnostic.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagnosticAdvice {
    /// Original diagnostic message that was classified.
    pub message: String,
    /// Predicted diagnostic class.
    pub predicted_class: DiagnosticClass,
    /// Ensemble vote confidence in `[0.0, 1.0]`.
    pub confidence: f64,
    /// Actionable fix hint corresponding to `predicted_class`.
    pub fix_hint: &'static str,
    /// Per-class ensemble vote counts in canonical [`DiagnosticClass::ALL`] order.
    pub class_votes: [usize; NUM_CLASSES],
}

/// Summary report produced by stratified `k`-fold cross-validation.
#[derive(Debug, Clone, PartialEq)]
pub struct CvReport {
    /// Number of cross-validation folds.
    pub folds: usize,
    /// Total number of evaluated samples.
    pub total_samples: usize,
    /// Total number of correctly classified samples.
    pub correct: usize,
    /// Overall classification accuracy in `[0.0, 1.0]`.
    pub accuracy: f64,
    /// Correctly classified sample count per class.
    pub per_class_correct: [usize; NUM_CLASSES],
    /// Total sample count per class.
    pub per_class_total: [usize; NUM_CLASSES],
    /// Confusion matrix indexed as `[actual][predicted]`.
    pub confusion: [[usize; NUM_CLASSES]; NUM_CLASSES],
    /// Per-fold accuracy values.
    pub fold_accuracies: Vec<f64>,
}

/// Returns `true` if `ch` is a forbidden control, separator, invisible format,
/// or Unicode Bidi character.
#[must_use]
pub const fn is_forbidden_char(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0000..=0x001F
            | 0x007F..=0x009F
            | 0x061C
            | 0x200B..=0x200F
            | 0x2028..=0x202E
            | 0x2066..=0x2069
            | 0xFEFF
    )
}

/// Validates a raw diagnostic message before feature extraction.
pub fn validate_message(msg: &str) -> Result<(), OracleError> {
    if msg.len() > MAX_INPUT_BYTES {
        return Err(OracleError::InputTooLong {
            len: msg.len(),
            max: MAX_INPUT_BYTES,
        });
    }
    let mut has_non_ws = false;
    for ch in msg.chars() {
        if is_forbidden_char(ch) {
            return Err(OracleError::InvalidCharacter {
                code_point: ch as u32,
            });
        }
        if !ch.is_whitespace() {
            has_non_ws = true;
        }
    }
    if !has_non_ws {
        return Err(OracleError::EmptyInput);
    }
    Ok(())
}

/// Computes a safe split threshold between two strictly ordered finite values
/// (`val < next_val`), clamping to the lower endpoint `val` whenever floating-
/// point rounding (such as a 1-ULP gap) would round the midpoint up to
/// `next_val`.
#[must_use]
pub fn safe_midpoint(val: f32, next_val: f32) -> f32 {
    let mut threshold = val + 0.5 * (next_val - val);
    if !threshold.is_finite() || threshold >= next_val {
        threshold = val;
    }
    threshold
}

const PARSE_KEYWORDS: &[&str] = &[
    "expected",
    "unexpected",
    "syntax",
    "parse",
    "token",
    "eof",
    "semicolon",
    "unclosed",
    "delimiter",
    "bracket",
    "paren",
    "brace",
];

const TYPE_KEYWORDS: &[&str] = &[
    "type",
    "types",
    "mismatch",
    "mismatched",
    "incompatible",
    "coercion",
    "i32",
    "i64",
    "f64",
    "bool",
    "str",
    "string",
    "return",
];

const EFFECT_KEYWORDS: &[&str] = &[
    "effect",
    "effects",
    "pure",
    "impure",
    "io",
    "mutation",
    "side",
    "capability",
    "ambient",
    "forbidden",
    "console",
    "filesystem",
    "network",
];

const VERIFY_KEYWORDS: &[&str] = &[
    "requires",
    "ensures",
    "invariant",
    "contract",
    "proof",
    "obligation",
    "precondition",
    "postcondition",
    "verification",
    "verify",
    "assertion",
    "lean",
    "discharge",
];

const BORROW_KEYWORDS: &[&str] = &[
    "borrow",
    "borrowed",
    "borrows",
    "move",
    "moved",
    "ownership",
    "lifetime",
    "mutable",
    "immutable",
    "alias",
    "aliasing",
    "dangling",
];

const UNDEF_KEYWORDS: &[&str] = &[
    "undefined",
    "unresolved",
    "undeclared",
    "unknown",
    "scope",
    "symbol",
    "identifier",
    "binding",
    "import",
    "name",
];

const ARITY_KEYWORDS: &[&str] = &[
    "arity",
    "argument",
    "arguments",
    "parameter",
    "parameters",
    "takes",
    "supplied",
    "positional",
    "extra",
    "few",
    "many",
];

const EXHAUSTIVE_KEYWORDS: &[&str] = &[
    "exhaustive",
    "non",
    "arm",
    "arms",
    "pattern",
    "patterns",
    "match",
    "variant",
    "variants",
    "covered",
    "uncovered",
    "wildcard",
];

fn contains_token(table: &[&str], token: &str) -> bool {
    table.contains(&token)
}

fn is_code_with_prefix(token: &str, prefix: &str) -> bool {
    token.len() == 5
        && token.starts_with(prefix)
        && token[prefix.len()..].bytes().all(|b| b.is_ascii_digit())
}

fn score_bigram(prev: &str, curr: &str, features: &mut [f32; NUM_FEATURES]) {
    if matches!(
        (prev, curr),
        ("unexpected", "token")
            | ("unexpected", "eof")
            | ("syntax", "error")
            | ("unclosed", "delimiter")
            | ("expected", "semicolon")
            | ("parse", "error")
            | ("missing", "semicolon")
    ) {
        features[8] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("type", "mismatch")
            | ("mismatched", "types")
            | ("incompatible", "types")
            | ("expected", "type")
            | ("return", "type")
    ) {
        features[9] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("effect", "violation")
            | ("pure", "function")
            | ("side", "effect")
            | ("io", "effect")
            | ("impure", "call")
            | ("missing", "capability")
    ) {
        features[10] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("verification", "obligation")
            | ("proof", "obligation")
            | ("loop", "invariant")
            | ("precondition", "violated")
            | ("postcondition", "failed")
            | ("contract", "failed")
            | ("contract", "violated")
    ) {
        features[11] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("moved", "value")
            | ("already", "borrowed")
            | ("mutable", "borrow")
            | ("immutable", "borrow")
            | ("lifetime", "mismatch")
            | ("use", "after")
            | ("after", "move")
            | ("ownership", "error")
    ) {
        features[12] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("undefined", "symbol")
            | ("undefined", "variable")
            | ("not", "found")
            | ("in", "scope")
            | ("unresolved", "name")
            | ("unresolved", "symbol")
            | ("undeclared", "identifier")
            | ("unknown", "identifier")
    ) {
        features[13] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("arity", "mismatch")
            | ("wrong", "number")
            | ("too", "many")
            | ("too", "few")
            | ("arguments", "supplied")
            | ("argument", "count")
            | ("function", "takes")
    ) {
        features[14] += 1.0;
    }
    if matches!(
        (prev, curr),
        ("non", "exhaustive")
            | ("missing", "arm")
            | ("missing", "pattern")
            | ("not", "covered")
            | ("exhaustive", "match")
            | ("uncovered", "variant")
            | ("match", "arms")
    ) {
        features[15] += 1.0;
    }
}

#[derive(Default)]
struct StructuralCounts {
    token_count: usize,
    colon_or_arrow: usize,
    digit_chars: usize,
    quote_chars: usize,
}

fn scan_bytes_into_features(bytes: &[u8], features: &mut [f32; NUM_FEATURES]) -> StructuralCounts {
    let mut prev_token = String::new();
    let mut curr_token = String::new();
    let mut counts = StructuralCounts::default();

    for (idx, &b) in bytes.iter().enumerate() {
        counts.digit_chars += usize::from(b.is_ascii_digit());
        counts.quote_chars += usize::from(matches!(b, b'`' | b'\'' | b'"'));
        let is_arrow = b == b'-' && bytes.get(idx + 1) == Some(&b'>');
        counts.colon_or_arrow += usize::from(b == b':' || is_arrow);

        if b.is_ascii_alphanumeric() || b == b'_' {
            curr_token.push(b.to_ascii_lowercase() as char);
        } else if !curr_token.is_empty() {
            process_token(&curr_token, &prev_token, features);
            counts.token_count += 1;
            prev_token.clear();
            prev_token.push_str(&curr_token);
            curr_token.clear();
        }
    }

    if !curr_token.is_empty() {
        process_token(&curr_token, &prev_token, features);
        counts.token_count += 1;
    }

    counts
}

fn check_finite_row(row: &[f32; NUM_FEATURES]) -> Result<(), OracleError> {
    for (i, &val) in row.iter().enumerate() {
        if !val.is_finite() {
            return Err(OracleError::NonFiniteFeature { index: i });
        }
    }
    Ok(())
}

/// Extracts a deterministic, fixed-width feature vector from a compiler
/// diagnostic message in strict `O(n)` time.
///
/// Rejects empty/whitespace-only inputs, inputs longer than
/// [`MAX_INPUT_BYTES`], and inputs containing C0/DEL/C1 control characters,
/// line/paragraph separators, invisible format characters, or Bidi controls.
pub fn extract_features(msg: &str) -> Result<[f32; NUM_FEATURES], OracleError> {
    validate_message(msg)?;

    let mut features = [0.0_f32; NUM_FEATURES];
    let counts = scan_bytes_into_features(msg.as_bytes(), &mut features);

    let denom = counts.token_count.max(1) as f32;
    features[20] = counts.colon_or_arrow as f32 / denom;
    features[21] = counts.digit_chars as f32 / 8.0_f32;
    features[22] = counts.quote_chars as f32 / 8.0_f32;
    features[23] = counts.token_count as f32 / 64.0_f32;

    check_finite_row(&features)?;
    Ok(features)
}

fn process_token(token: &str, prev_token: &str, features: &mut [f32; NUM_FEATURES]) {
    if contains_token(PARSE_KEYWORDS, token) {
        features[0] += 1.0;
    }
    if contains_token(TYPE_KEYWORDS, token) {
        features[1] += 1.0;
    }
    if contains_token(EFFECT_KEYWORDS, token) {
        features[2] += 1.0;
    }
    if contains_token(VERIFY_KEYWORDS, token) {
        features[3] += 1.0;
    }
    if contains_token(BORROW_KEYWORDS, token) {
        features[4] += 1.0;
    }
    if contains_token(UNDEF_KEYWORDS, token) {
        features[5] += 1.0;
    }
    if contains_token(ARITY_KEYWORDS, token) {
        features[6] += 1.0;
    }
    if contains_token(EXHAUSTIVE_KEYWORDS, token) {
        features[7] += 1.0;
    }

    if !prev_token.is_empty() {
        score_bigram(prev_token, token, features);
    }

    if is_code_with_prefix(token, "e01") || is_code_with_prefix(token, "p00") {
        features[16] += 1.0;
    } else if is_code_with_prefix(token, "e02") || is_code_with_prefix(token, "t00") {
        features[17] += 1.0;
    } else if is_code_with_prefix(token, "e03") {
        features[18] += 1.0;
    } else if is_code_with_prefix(token, "e04") || is_code_with_prefix(token, "v00") {
        features[19] += 1.0;
    }
}

/// Deterministic SplitMix64 PRNG used for reproducible bootstrap and feature
/// subsampling.
#[derive(Debug, Clone)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as usize
    }
}

#[derive(Debug, Clone)]
enum TreeNode {
    Leaf {
        prediction: DiagnosticClass,
    },
    Split {
        feature_idx: usize,
        threshold: f32,
        left: usize,
        right: usize,
    },
}

/// A single pure-Rust CART decision tree with bounded node count.
#[derive(Debug, Clone)]
pub struct DecisionTree {
    nodes: Vec<TreeNode>,
}

impl DecisionTree {
    /// Returns the total number of allocated nodes in this tree.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Predicts the [`DiagnosticClass`] for a validated feature vector.
    #[must_use]
    pub fn predict_features(&self, features: &[f32; NUM_FEATURES]) -> DiagnosticClass {
        let mut idx = 0usize;
        while let Some(node) = self.nodes.get(idx) {
            match *node {
                TreeNode::Leaf { prediction } => return prediction,
                TreeNode::Split {
                    feature_idx,
                    threshold,
                    left,
                    right,
                } => {
                    idx = if features[feature_idx] <= threshold {
                        left
                    } else {
                        right
                    };
                }
            }
        }
        DiagnosticClass::ParseSyntax
    }

    /// Trains a deterministic CART decision tree directly on pre-extracted
    /// feature vectors and labels.
    pub fn train_from_features(
        features: &[[f32; NUM_FEATURES]],
        labels: &[DiagnosticClass],
        max_depth: usize,
        min_samples_leaf: usize,
        max_nodes_per_tree: usize,
        feature_subset: &[usize],
    ) -> Result<Self, OracleError> {
        validate_tree_inputs(
            features,
            labels,
            max_depth,
            min_samples_leaf,
            max_nodes_per_tree,
            feature_subset,
        )?;

        let all_indices: Vec<usize> = (0..features.len()).collect();
        let root_pred = majority_class(&all_indices, labels);
        let mut nodes = vec![TreeNode::Leaf {
            prediction: root_pred,
        }];

        // Iterative deterministic worklist (BFS order) so node budget is
        // allocated cleanly by shallowest levels first without deep recursion.
        let mut queue: Vec<(usize, Vec<usize>, usize)> = vec![(0, all_indices, 0)];
        let mut head = 0usize;

        while head < queue.len() {
            let (node_idx, sample_indices, depth) = (
                queue[head].0,
                std::mem::take(&mut queue[head].1),
                queue[head].2,
            );
            head += 1;

            if !can_split_node(
                depth,
                max_depth,
                &sample_indices,
                labels,
                min_samples_leaf,
                nodes.len(),
                max_nodes_per_tree,
            ) {
                continue;
            }

            if let Some((left_child, right_child)) = split_node_in_place(
                &mut nodes,
                node_idx,
                features,
                labels,
                &sample_indices,
                feature_subset,
                min_samples_leaf,
            ) {
                queue.push((left_child.0, left_child.1, depth + 1));
                queue.push((right_child.0, right_child.1, depth + 1));
            }
        }

        Ok(Self { nodes })
    }
}

fn validate_tree_inputs(
    features: &[[f32; NUM_FEATURES]],
    labels: &[DiagnosticClass],
    max_depth: usize,
    min_samples_leaf: usize,
    max_nodes_per_tree: usize,
    feature_subset: &[usize],
) -> Result<(), OracleError> {
    if features.is_empty() || features.len() != labels.len() {
        return Err(OracleError::InvalidDataset {
            reason: "features and labels must be non-empty and have equal length",
        });
    }
    if max_depth == 0 || max_depth > MAX_TREE_DEPTH {
        return Err(OracleError::InvalidConfig {
            reason: "max_depth must be in 1..=MAX_TREE_DEPTH",
        });
    }
    if min_samples_leaf == 0 {
        return Err(OracleError::InvalidConfig {
            reason: "min_samples_leaf must be at least 1",
        });
    }
    if max_nodes_per_tree == 0 || max_nodes_per_tree > MAX_NODES_PER_TREE {
        return Err(OracleError::InvalidConfig {
            reason: "max_nodes_per_tree must be in 1..=MAX_NODES_PER_TREE",
        });
    }
    if feature_subset.is_empty() || feature_subset.iter().any(|&f| f >= NUM_FEATURES) {
        return Err(OracleError::InvalidConfig {
            reason: "feature_subset must be non-empty with indices < NUM_FEATURES",
        });
    }
    for row in features {
        check_finite_row(row)?;
    }
    Ok(())
}

fn can_split_node(
    depth: usize,
    max_depth: usize,
    sample_indices: &[usize],
    labels: &[DiagnosticClass],
    min_samples_leaf: usize,
    current_nodes: usize,
    max_nodes_per_tree: usize,
) -> bool {
    // Enforce MAX_NODES_PER_TREE strictly BEFORE creating the 2 children.
    depth < max_depth
        && sample_indices.len() >= min_samples_leaf.saturating_mul(2)
        && current_nodes.saturating_add(2) <= max_nodes_per_tree
        && !is_pure(sample_indices, labels)
}

type ChildPartition = ((usize, Vec<usize>), (usize, Vec<usize>));

fn split_node_in_place(
    nodes: &mut Vec<TreeNode>,
    node_idx: usize,
    features: &[[f32; NUM_FEATURES]],
    labels: &[DiagnosticClass],
    sample_indices: &[usize],
    feature_subset: &[usize],
    min_samples_leaf: usize,
) -> Option<ChildPartition> {
    let (best_feat, best_thresh) = find_best_split(
        features,
        labels,
        sample_indices,
        feature_subset,
        min_samples_leaf,
    )?;

    let (left_indices, right_indices) =
        partition_indices(features, sample_indices, best_feat, best_thresh);
    if left_indices.len() < min_samples_leaf || right_indices.len() < min_samples_leaf {
        return None;
    }

    let left_idx = nodes.len();
    nodes.push(TreeNode::Leaf {
        prediction: majority_class(&left_indices, labels),
    });
    let right_idx = nodes.len();
    nodes.push(TreeNode::Leaf {
        prediction: majority_class(&right_indices, labels),
    });

    nodes[node_idx] = TreeNode::Split {
        feature_idx: best_feat,
        threshold: best_thresh,
        left: left_idx,
        right: right_idx,
    };

    Some(((left_idx, left_indices), (right_idx, right_indices)))
}

fn partition_indices(
    features: &[[f32; NUM_FEATURES]],
    sample_indices: &[usize],
    feat_idx: usize,
    threshold: f32,
) -> (Vec<usize>, Vec<usize>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    for &si in sample_indices {
        if features[si][feat_idx] <= threshold {
            left.push(si);
        } else {
            right.push(si);
        }
    }
    (left, right)
}

fn class_counts(indices: &[usize], labels: &[DiagnosticClass]) -> [usize; NUM_CLASSES] {
    let mut counts = [0usize; NUM_CLASSES];
    for &idx in indices {
        counts[labels[idx].index()] += 1;
    }
    counts
}

fn is_pure(indices: &[usize], labels: &[DiagnosticClass]) -> bool {
    let Some(&first) = indices.first() else {
        return true;
    };
    let target = labels[first];
    indices.iter().all(|&i| labels[i] == target)
}

fn majority_class(indices: &[usize], labels: &[DiagnosticClass]) -> DiagnosticClass {
    let counts = class_counts(indices, labels);
    let mut best_idx = 0usize;
    let mut best_count = 0usize;
    for (ci, &count) in counts.iter().enumerate() {
        if count > best_count {
            best_count = count;
            best_idx = ci;
        }
    }
    DiagnosticClass::from_index(best_idx).unwrap_or(DiagnosticClass::ParseSyntax)
}

fn gini_from_counts(counts: &[usize; NUM_CLASSES], total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let denom = total as f64;
    let mut sum_sq = 0.0_f64;
    for &c in counts {
        let p = (c as f64) / denom;
        sum_sq += p * p;
    }
    1.0 - sum_sq
}

fn is_better_split(candidate: (f64, usize, f32), current: Option<(f64, usize, f32)>) -> bool {
    let Some((best_gain, best_feat, best_thresh)) = current else {
        return true;
    };
    let (gain, feat_idx, threshold) = candidate;
    match gain.total_cmp(&best_gain) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match feat_idx.cmp(&best_feat) {
            std::cmp::Ordering::Less => true,
            std::cmp::Ordering::Greater => false,
            std::cmp::Ordering::Equal => threshold.total_cmp(&best_thresh).is_lt(),
        },
    }
}

fn evaluate_feature_splits(
    pairs: &[(f32, usize)],
    feat_idx: usize,
    parent_counts: &[usize; NUM_CLASSES],
    parent_gini: f64,
    min_samples_leaf: usize,
    best: &mut Option<(f64, usize, f32)>,
) {
    let total = pairs.len();
    let mut left_counts = [0usize; NUM_CLASSES];
    let mut right_counts = *parent_counts;

    for pos in 0..(total - 1) {
        let (val, class_idx) = pairs[pos];
        let next_val = pairs[pos + 1].0;

        left_counts[class_idx] += 1;
        right_counts[class_idx] -= 1;

        let left_n = pos + 1;
        let right_n = total - left_n;
        if val >= next_val || left_n < min_samples_leaf || right_n < min_samples_leaf {
            continue;
        }

        let threshold = safe_midpoint(val, next_val);
        let left_gini = gini_from_counts(&left_counts, left_n);
        let right_gini = gini_from_counts(&right_counts, right_n);
        let weighted =
            ((left_n as f64) * left_gini + (right_n as f64) * right_gini) / (total as f64);
        let gain = parent_gini - weighted;

        if gain > 1e-12 && is_better_split((gain, feat_idx, threshold), *best) {
            *best = Some((gain, feat_idx, threshold));
        }
    }
}

fn find_best_split(
    features: &[[f32; NUM_FEATURES]],
    labels: &[DiagnosticClass],
    indices: &[usize],
    feature_subset: &[usize],
    min_samples_leaf: usize,
) -> Option<(usize, f32)> {
    let total = indices.len();
    let parent_counts = class_counts(indices, labels);
    let parent_gini = gini_from_counts(&parent_counts, total);

    let mut best: Option<(f64, usize, f32)> = None;
    let mut pairs: Vec<(f32, usize)> = Vec::with_capacity(total);

    for &feat_idx in feature_subset {
        pairs.clear();
        for &si in indices {
            pairs.push((features[si][feat_idx], labels[si].index()));
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        evaluate_feature_splits(
            &pairs,
            feat_idx,
            &parent_counts,
            parent_gini,
            min_samples_leaf,
            &mut best,
        );
    }

    best.map(|(_, feat, thresh)| (feat, thresh))
}

/// Pure-Rust deterministic ensemble of CART decision trees for compiler
/// diagnostic classification.
#[derive(Debug, Clone)]
pub struct ErrorOracleForest {
    trees: Vec<DecisionTree>,
}

impl ErrorOracleForest {
    /// Trains a deterministic [`ErrorOracleForest`] from labeled samples.
    pub fn train(samples: &[Sample], config: &ForestConfig) -> Result<Self, OracleError> {
        config.validate()?;
        if samples.is_empty() {
            return Err(OracleError::InvalidDataset {
                reason: "training dataset must not be empty",
            });
        }

        let mut features = Vec::with_capacity(samples.len());
        let mut labels = Vec::with_capacity(samples.len());
        for sample in samples {
            features.push(extract_features(&sample.message)?);
            labels.push(sample.label);
        }

        Self::train_from_extracted(&features, &labels, config)
    }

    fn train_from_extracted(
        features: &[[f32; NUM_FEATURES]],
        labels: &[DiagnosticClass],
        config: &ForestConfig,
    ) -> Result<Self, OracleError> {
        config.validate()?;
        if features.is_empty() || features.len() != labels.len() {
            return Err(OracleError::InvalidDataset {
                reason: "extracted dataset must be non-empty",
            });
        }

        let n = features.len();
        let all_features: [usize; NUM_FEATURES] = std::array::from_fn(|i| i);
        let mut trees = Vec::with_capacity(config.num_trees);
        let mut seed_rng = SplitMix64::new(config.seed);

        for tree_idx in 0..config.num_trees {
            let mut rng = SplitMix64::new(seed_rng.next_u64());

            // Tree 0 trains on the full dataset and full feature set for a
            // stable baseline; subsequent trees use deterministic bootstrap
            // sampling + feature subsampling (20 of 24 features).
            let (boot_features, boot_labels, subset) = if tree_idx == 0 {
                (features.to_vec(), labels.to_vec(), all_features.to_vec())
            } else {
                let mut bf = Vec::with_capacity(n);
                let mut bl = Vec::with_capacity(n);
                for _ in 0..n {
                    let pick = rng.next_usize(n);
                    bf.push(features[pick]);
                    bl.push(labels[pick]);
                }

                let mut perm = all_features;
                for i in (1..NUM_FEATURES).rev() {
                    let j = rng.next_usize(i + 1);
                    perm.swap(i, j);
                }
                let mut sub = perm[..20].to_vec();
                sub.sort_unstable();
                (bf, bl, sub)
            };

            let tree = DecisionTree::train_from_features(
                &boot_features,
                &boot_labels,
                config.max_depth,
                config.min_samples_leaf,
                config.max_nodes_per_tree,
                &subset,
            )?;
            trees.push(tree);
        }

        Ok(Self { trees })
    }

    /// Returns the number of trees in this ensemble.
    #[must_use]
    pub fn tree_count(&self) -> usize {
        self.trees.len()
    }

    /// Returns the maximum node count observed across all trees in this forest.
    #[must_use]
    pub fn max_tree_nodes(&self) -> usize {
        self.trees
            .iter()
            .map(DecisionTree::node_count)
            .max()
            .unwrap_or(0)
    }

    /// Predicts the diagnostic class and vote distribution from pre-extracted
    /// features using deterministic majority voting (ties broken by lowest
    /// canonical class index).
    #[must_use]
    pub fn predict_features(
        &self,
        features: &[f32; NUM_FEATURES],
    ) -> (DiagnosticClass, [usize; NUM_CLASSES]) {
        let mut votes = [0usize; NUM_CLASSES];
        for tree in &self.trees {
            let pred = tree.predict_features(features);
            votes[pred.index()] += 1;
        }
        let mut best_idx = 0usize;
        let mut best_votes = 0usize;
        for (ci, &count) in votes.iter().enumerate() {
            if count > best_votes {
                best_votes = count;
                best_idx = ci;
            }
        }
        let class = DiagnosticClass::from_index(best_idx).unwrap_or(DiagnosticClass::ParseSyntax);
        (class, votes)
    }

    /// Classifies a raw compiler diagnostic message and returns structured
    /// [`DiagnosticAdvice`].
    pub fn advise(&self, msg: &str) -> Result<DiagnosticAdvice, OracleError> {
        let features = extract_features(msg)?;
        let (predicted_class, class_votes) = self.predict_features(&features);
        let total_votes = self.trees.len().max(1) as f64;
        let confidence = (class_votes[predicted_class.index()] as f64) / total_votes;

        Ok(DiagnosticAdvice {
            message: msg.to_owned(),
            predicted_class,
            confidence,
            fix_hint: predicted_class.fix_hint(),
            class_votes,
        })
    }
}

fn assign_stratified_folds(labels: &[DiagnosticClass], k: usize) -> Vec<usize> {
    let mut fold_assignments = vec![0usize; labels.len()];
    let mut fold_cursor = 0usize;
    for class in DiagnosticClass::ALL {
        for (idx, &label) in labels.iter().enumerate() {
            if label == class {
                fold_assignments[idx] = fold_cursor % k;
                fold_cursor += 1;
            }
        }
    }
    fold_assignments
}

type FoldSplit = (Vec<[f32; NUM_FEATURES]>, Vec<DiagnosticClass>, Vec<usize>);

fn build_fold_split(
    all_features: &[[f32; NUM_FEATURES]],
    all_labels: &[DiagnosticClass],
    fold_assignments: &[usize],
    test_fold: usize,
) -> Result<FoldSplit, OracleError> {
    let mut train_features = Vec::new();
    let mut train_labels = Vec::new();
    let mut test_indices = Vec::new();

    for (idx, &assigned_fold) in fold_assignments.iter().enumerate() {
        if assigned_fold == test_fold {
            test_indices.push(idx);
        } else {
            train_features.push(all_features[idx]);
            train_labels.push(all_labels[idx]);
        }
    }

    if train_features.is_empty() || test_indices.is_empty() {
        return Err(OracleError::InvalidDataset {
            reason: "each cross-validation fold must have non-empty train and test splits",
        });
    }

    Ok((train_features, train_labels, test_indices))
}

/// Evaluates an [`ErrorOracleForest`] using deterministic stratified `k`-fold
/// cross-validation.
///
/// Validates all samples before partitioning or filtering, and assigns folds
/// via per-class round-robin without resetting the fold cursor across classes.
pub fn evaluate_kfold(
    samples: &[Sample],
    k: usize,
    config: &ForestConfig,
) -> Result<CvReport, OracleError> {
    config.validate()?;
    if k < 2 {
        return Err(OracleError::InvalidConfig {
            reason: "k must be at least 2",
        });
    }
    if samples.len() < k {
        return Err(OracleError::InvalidDataset {
            reason: "dataset must contain at least k samples",
        });
    }

    // Validate and extract features for ALL samples BEFORE any fold filtering.
    let mut all_features = Vec::with_capacity(samples.len());
    let mut all_labels = Vec::with_capacity(samples.len());
    for sample in samples {
        all_features.push(extract_features(&sample.message)?);
        all_labels.push(sample.label);
    }

    let fold_assignments = assign_stratified_folds(&all_labels, k);
    let mut total_correct = 0usize;
    let mut per_class_correct = [0usize; NUM_CLASSES];
    let mut per_class_total = [0usize; NUM_CLASSES];
    let mut confusion = [[0usize; NUM_CLASSES]; NUM_CLASSES];
    let mut fold_accuracies = Vec::with_capacity(k);

    for test_fold in 0..k {
        let (train_features, train_labels, test_indices) =
            build_fold_split(&all_features, &all_labels, &fold_assignments, test_fold)?;
        let fold_config = ForestConfig {
            seed: config
                .seed
                .wrapping_add((test_fold as u64).wrapping_mul(0xD1B5_4A32_D192_ED03)),
            ..*config
        };
        let forest =
            ErrorOracleForest::train_from_extracted(&train_features, &train_labels, &fold_config)?;

        let mut fold_correct = 0usize;
        for &idx in &test_indices {
            let actual = all_labels[idx];
            let (predicted, _) = forest.predict_features(&all_features[idx]);
            per_class_total[actual.index()] += 1;
            confusion[actual.index()][predicted.index()] += 1;
            if predicted == actual {
                total_correct += 1;
                fold_correct += 1;
                per_class_correct[actual.index()] += 1;
            }
        }
        fold_accuracies.push((fold_correct as f64) / (test_indices.len() as f64));
    }

    let accuracy = (total_correct as f64) / (samples.len() as f64);

    Ok(CvReport {
        folds: k,
        total_samples: samples.len(),
        correct: total_correct,
        accuracy,
        per_class_correct,
        per_class_total,
        confusion,
        fold_accuracies,
    })
}

fn push_bounded(out: &mut String, piece: &str, max_bytes: usize) -> Result<(), OracleError> {
    let Some(next_len) = out.len().checked_add(piece.len()) else {
        return Err(OracleError::ReportTooLarge { limit: max_bytes });
    };
    if next_len > max_bytes {
        return Err(OracleError::ReportTooLarge { limit: max_bytes });
    }
    out.push_str(piece);
    Ok(())
}

fn push_json_escaped(out: &mut String, text: &str, max_bytes: usize) -> Result<(), OracleError> {
    push_bounded(out, "\"", max_bytes)?;
    let mut utf8_buf = [0u8; 4];
    for ch in text.chars() {
        let cp = ch as u32;
        match ch {
            '"' => push_bounded(out, "\\\"", max_bytes)?,
            '\\' => push_bounded(out, "\\\\", max_bytes)?,
            '\u{0008}' => push_bounded(out, "\\b", max_bytes)?,
            '\u{000C}' => push_bounded(out, "\\f", max_bytes)?,
            '\n' => push_bounded(out, "\\n", max_bytes)?,
            '\r' => push_bounded(out, "\\r", max_bytes)?,
            '\t' => push_bounded(out, "\\t", max_bytes)?,
            _ if is_forbidden_char(ch) => {
                let esc = format!("\\u{cp:04x}");
                push_bounded(out, &esc, max_bytes)?;
            }
            _ => {
                let encoded = ch.encode_utf8(&mut utf8_buf);
                push_bounded(out, encoded, max_bytes)?;
            }
        }
    }
    push_bounded(out, "\"", max_bytes)
}

fn format_finite_f64(value: f64, index: usize) -> Result<String, OracleError> {
    if !value.is_finite() {
        return Err(OracleError::NonFiniteFeature { index });
    }
    Ok(format!("{value:.6}"))
}

fn push_advice_json(
    out: &mut String,
    advice: &DiagnosticAdvice,
    max_bytes: usize,
) -> Result<(), OracleError> {
    push_bounded(out, "{\"diagnostic\":", max_bytes)?;
    push_json_escaped(out, &advice.message, max_bytes)?;
    push_bounded(out, ",\"predicted_class\":", max_bytes)?;
    push_json_escaped(out, advice.predicted_class.as_str(), max_bytes)?;
    push_bounded(out, ",\"confidence\":", max_bytes)?;
    let conf = format_finite_f64(advice.confidence, 0)?;
    push_bounded(out, &conf, max_bytes)?;
    push_bounded(out, ",\"fix_hint\":", max_bytes)?;
    push_json_escaped(out, advice.fix_hint, max_bytes)?;
    push_bounded(out, ",\"class_votes\":{", max_bytes)?;
    for (idx, class) in DiagnosticClass::ALL.iter().enumerate() {
        if idx > 0 {
            push_bounded(out, ",", max_bytes)?;
        }
        push_json_escaped(out, class.as_str(), max_bytes)?;
        push_bounded(out, ":", max_bytes)?;
        let count_str = advice.class_votes[idx].to_string();
        push_bounded(out, &count_str, max_bytes)?;
    }
    push_bounded(out, "}}", max_bytes)
}

/// Renders a single [`DiagnosticAdvice`] as strict RFC 8259 JSON, enforcing
/// [`MAX_REPORT_BYTES`] incrementally before every append.
pub fn render_advice_json(advice: &DiagnosticAdvice) -> Result<String, OracleError> {
    render_advice_json_with_limit(advice, MAX_REPORT_BYTES)
}

/// Renders a single [`DiagnosticAdvice`] as strict RFC 8259 JSON with an
/// explicit maximum byte limit checked before every append.
pub fn render_advice_json_with_limit(
    advice: &DiagnosticAdvice,
    max_bytes: usize,
) -> Result<String, OracleError> {
    let mut out = String::new();
    push_advice_json(&mut out, advice, max_bytes)?;
    Ok(out)
}

/// Renders a [`CvReport`] plus sample [`DiagnosticAdvice`] entries as strict
/// RFC 8259 JSON, enforcing [`MAX_REPORT_BYTES`] incrementally before every
/// append.
pub fn render_cv_report_json(
    report: &CvReport,
    sample_advice: &[DiagnosticAdvice],
) -> Result<String, OracleError> {
    render_cv_report_json_with_limit(report, sample_advice, MAX_REPORT_BYTES)
}

/// Renders a [`CvReport`] plus sample [`DiagnosticAdvice`] entries as strict
/// RFC 8259 JSON with an explicit maximum byte limit checked before every
/// append.
pub fn render_cv_report_json_with_limit(
    report: &CvReport,
    sample_advice: &[DiagnosticAdvice],
    max_bytes: usize,
) -> Result<String, OracleError> {
    let mut out = String::new();
    push_bounded(&mut out, "{\"folds\":", max_bytes)?;
    push_bounded(&mut out, &report.folds.to_string(), max_bytes)?;
    push_bounded(&mut out, ",\"total_samples\":", max_bytes)?;
    push_bounded(&mut out, &report.total_samples.to_string(), max_bytes)?;
    push_bounded(&mut out, ",\"correct\":", max_bytes)?;
    push_bounded(&mut out, &report.correct.to_string(), max_bytes)?;
    push_bounded(&mut out, ",\"accuracy\":", max_bytes)?;
    let acc = format_finite_f64(report.accuracy, 0)?;
    push_bounded(&mut out, &acc, max_bytes)?;
    push_bounded(&mut out, ",\"fold_accuracies\":[", max_bytes)?;
    for (i, &fa) in report.fold_accuracies.iter().enumerate() {
        if i > 0 {
            push_bounded(&mut out, ",", max_bytes)?;
        }
        let fa_str = format_finite_f64(fa, i)?;
        push_bounded(&mut out, &fa_str, max_bytes)?;
    }
    push_bounded(&mut out, "],\"per_class\":{", max_bytes)?;
    for (idx, class) in DiagnosticClass::ALL.iter().enumerate() {
        if idx > 0 {
            push_bounded(&mut out, ",", max_bytes)?;
        }
        push_json_escaped(&mut out, class.as_str(), max_bytes)?;
        push_bounded(&mut out, ":{\"correct\":", max_bytes)?;
        push_bounded(
            &mut out,
            &report.per_class_correct[idx].to_string(),
            max_bytes,
        )?;
        push_bounded(&mut out, ",\"total\":", max_bytes)?;
        push_bounded(
            &mut out,
            &report.per_class_total[idx].to_string(),
            max_bytes,
        )?;
        push_bounded(&mut out, "}", max_bytes)?;
    }
    push_bounded(&mut out, "},\"sample_advice\":[", max_bytes)?;
    for (idx, advice) in sample_advice.iter().enumerate() {
        if idx > 0 {
            push_bounded(&mut out, ",", max_bytes)?;
        }
        push_advice_json(&mut out, advice, max_bytes)?;
    }
    push_bounded(&mut out, "]}\n", max_bytes)?;
    Ok(out)
}

/// Returns a deterministic 80-sample benchmark corpus (10 realistic diagnostics
/// for each of the 8 [`DiagnosticClass`] variants).
#[must_use]
pub fn sample_diagnostics() -> Vec<Sample> {
    let entries: &[(&str, DiagnosticClass)] = &[
        // ParseSyntax (10)
        (
            "E0101: syntax error: unexpected token ';' in expression",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0102: parse error: expected semicolon after let statement",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0103: unclosed delimiter '(' at end of block",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0104: unexpected eof while parsing function body",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0105: syntax error: expected token '{' after fn signature",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0106: parse error: unexpected token ')' with no matching paren",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0107: unclosed delimiter '[' in array literal",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0108: syntax error: missing semicolon before next statement",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0109: parse error: unexpected token 'else' without matching brace",
            DiagnosticClass::ParseSyntax,
        ),
        (
            "E0110: syntax error: expected closing bracket before eof",
            DiagnosticClass::ParseSyntax,
        ),
        // TypeMismatch (10)
        (
            "E0201: type mismatch: expected i64, found string",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0202: mismatched types in return type: expected bool, found i32",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0203: incompatible types for binary operator '+': f64 and str",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0204: type mismatch in let binding: expected f64, found bool",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0205: mismatched types: cannot apply coercion from string to i64",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0206: type mismatch in branch: then returns i32, else returns str",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0207: incompatible types in assignment: expected bool, found f64",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0208: mismatched types in return value: expected string, found i64",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0209: type mismatch: expected i32 element type, found bool",
            DiagnosticClass::TypeMismatch,
        ),
        (
            "E0210: incompatible types in comparison: i64 and string",
            DiagnosticClass::TypeMismatch,
        ),
        // EffectViolation (10)
        (
            "E0301: effect violation: io effect forbidden inside pure function",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0302: pure function cannot perform side effect console write",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0303: effect violation: missing capability 'filesystem' for read",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0304: impure call to network socket in pure context",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0305: effect violation: ambient mutation not permitted in pure block",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0306: missing capability 'io' required by callee effect set",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0307: effect violation: forbidden side effect in deterministic kernel",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0308: impure call invokes console io inside pure function",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0309: effect violation: filesystem capability not declared on signature",
            DiagnosticClass::EffectViolation,
        ),
        (
            "E0310: pure function rejects ambient network effect",
            DiagnosticClass::EffectViolation,
        ),
        // VerificationObligation (10)
        (
            "E0401: verification obligation failed: precondition violated on entry",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0402: proof obligation could not discharge loop invariant",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0403: contract failed: postcondition failed for ensures clause",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0404: verification obligation: requires clause not proven by lean",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0405: contract violated: assertion cannot be discharged at return",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0406: proof obligation failed: loop invariant not preserved",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0407: verification obligation: ensures postcondition failed to verify",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0408: contract failed: requires precondition violated at call site",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0409: lean proof obligation unresolved for numeric bound invariant",
            DiagnosticClass::VerificationObligation,
        ),
        (
            "E0410: verification obligation: contract assertion failed to discharge",
            DiagnosticClass::VerificationObligation,
        ),
        // BorrowOwnership (10)
        (
            "E0501: use after move of moved value 'buf'",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0502: cannot create mutable borrow of value already borrowed",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0503: lifetime mismatch: borrowed value does not live long enough",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0504: ownership error: value moved into closure and used later",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0505: aliasing violation: immutable borrow overlaps mutable borrow",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0506: dangling reference: borrowed value dropped before lifetime ends",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0507: cannot borrow 'state' as mutable while already borrowed",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0508: use after move: moved value cannot be borrowed again",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0509: lifetime mismatch in returned reference from local borrow",
            DiagnosticClass::BorrowOwnership,
        ),
        (
            "E0510: ownership error: concurrent mutable borrows cause aliasing",
            DiagnosticClass::BorrowOwnership,
        ),
        // UndefinedSymbol (10)
        (
            "E0601: undefined symbol 'compute_hash' not found in scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0602: unresolved name 'Matrix' in current module scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0603: undeclared identifier 'total_count' in scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0604: unknown identifier 'parse_header' not found",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0605: undefined variable 'acc' not found in scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0606: unresolved symbol 'Config' missing import in scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0607: undeclared identifier 'cursor' has no binding in scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0608: undefined symbol 'emit_ir' not found in module",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0609: unknown identifier 'window_size' unresolved name",
            DiagnosticClass::UndefinedSymbol,
        ),
        (
            "E0610: unresolved symbol 'Ledger' not found in scope",
            DiagnosticClass::UndefinedSymbol,
        ),
        // ArityMismatch (10)
        (
            "E0701: arity mismatch: function takes 2 arguments but 3 supplied",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0702: wrong number of arguments supplied to 'clamp': takes 3, got 2",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0703: too many arguments supplied for positional parameters",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0704: too few arguments: function takes 4 parameters, 1 supplied",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0705: arity mismatch: constructor takes 2 parameters, 0 supplied",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0706: argument count error: extra positional argument supplied",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0707: wrong number of arguments: takes 1 parameter, 2 supplied",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0708: arity mismatch: too many positional arguments supplied",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0709: argument count mismatch: function takes 3 arguments, too few given",
            DiagnosticClass::ArityMismatch,
        ),
        (
            "E0710: arity mismatch: 5 arguments supplied for 2 parameters",
            DiagnosticClass::ArityMismatch,
        ),
        // NonExhaustiveMatch (10)
        (
            "E0801: non-exhaustive match: missing arm for variant 'Err'",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0802: match arms are non-exhaustive: pattern 'None' not covered",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0803: non-exhaustive match expression: uncovered variant 'Pending'",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0804: missing pattern in match: variants 'Red' and 'Blue' not covered",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0805: non-exhaustive patterns: add missing arm or wildcard '_'",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0806: match expression not covered: missing arm for enum variant",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0807: non-exhaustive match: uncovered variant 'Timeout' in arms",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0808: missing pattern: wildcard arm required for exhaustive match",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0809: non-exhaustive match arms: variant 'Closed' not covered",
            DiagnosticClass::NonExhaustiveMatch,
        ),
        (
            "E0810: match arms missing pattern for uncovered variant 'Retry'",
            DiagnosticClass::NonExhaustiveMatch,
        ),
    ];

    entries
        .iter()
        .map(|&(msg, label)| Sample::new(msg, label))
        .collect()
}

/// Runs end-to-end verification on [`sample_diagnostics`]:
/// 1. Executes deterministic stratified 5-fold cross-validation.
/// 2. Asserts overall accuracy `>= MIN_VERIFY_ACCURACY` (95%).
/// 3. Trains the full [`ErrorOracleForest`] and generates one advice record per
///    diagnostic class.
/// 4. Renders the combined RFC 8259 JSON report within [`MAX_REPORT_BYTES`].
pub fn verify_sample_oracle() -> Result<(CvReport, String), OracleError> {
    let samples = sample_diagnostics();
    let config = ForestConfig::default();
    let report = evaluate_kfold(&samples, 5, &config)?;
    if report.accuracy < MIN_VERIFY_ACCURACY {
        return Err(OracleError::InvalidDataset {
            reason: "5-fold CV accuracy fell below 95% threshold",
        });
    }

    let forest = ErrorOracleForest::train(&samples, &config)?;
    let mut advice = Vec::with_capacity(NUM_CLASSES);
    for class in DiagnosticClass::ALL {
        let exemplar =
            samples
                .iter()
                .find(|s| s.label == class)
                .ok_or(OracleError::InvalidDataset {
                    reason: "missing exemplar for diagnostic class",
                })?;
        advice.push(forest.advise(&exemplar.message)?);
    }

    let json = render_cv_report_json(&report, &advice)?;
    Ok((report, json))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kfold_five_fold_accuracy_exceeds_95_percent_and_is_deterministic() {
        let samples = sample_diagnostics();
        let config = ForestConfig::default();

        let report_a = evaluate_kfold(&samples, 5, &config).expect("5-fold CV should succeed");
        let report_b =
            evaluate_kfold(&samples, 5, &config).expect("5-fold CV should be deterministic");

        assert_eq!(report_a, report_b);
        assert_eq!(report_a.folds, 5);
        assert_eq!(report_a.total_samples, samples.len());
        assert!(
            report_a.accuracy >= MIN_VERIFY_ACCURACY,
            "expected >= 95% accuracy, got {:.4}",
            report_a.accuracy
        );
        for total in report_a.per_class_total {
            assert_eq!(total, 10);
        }
    }

    #[test]
    fn one_ulp_midpoint_clamps_to_lower_endpoint_and_splits_cleanly() {
        // Odd significand LSB so raw `val + 0.5 * (next_val - val)` rounds UP
        // to `next_val` under IEEE 754 round-to-nearest-even, exercising the clamp.
        let val = f32::from_bits(1.0_f32.to_bits() + 1);
        let next_val = f32::from_bits(val.to_bits() + 1);
        assert!(val < next_val);
        assert_eq!(val + 0.5_f32 * (next_val - val), next_val);

        let threshold = safe_midpoint(val, next_val);
        assert_eq!(threshold, val);
        assert!(val <= threshold && threshold < next_val);

        // Overflow branch (-f32::MAX, f32::MAX) and subnormal 1-ULP pair.
        assert_eq!(safe_midpoint(-f32::MAX, f32::MAX), -f32::MAX);
        let sub_a = f32::from_bits(1);
        let sub_b = f32::from_bits(2);
        let sub_mid = safe_midpoint(sub_a, sub_b);
        assert!(sub_a <= sub_mid && sub_mid < sub_b);

        // Train a decision tree on two classes separated only by 1 ULP on feature 0.
        let mut f_left = [0.0_f32; NUM_FEATURES];
        f_left[0] = val;
        let mut f_right = [0.0_f32; NUM_FEATURES];
        f_right[0] = next_val;

        let features = [f_left, f_left, f_right, f_right];
        let labels = [
            DiagnosticClass::ParseSyntax,
            DiagnosticClass::ParseSyntax,
            DiagnosticClass::TypeMismatch,
            DiagnosticClass::TypeMismatch,
        ];
        let tree = DecisionTree::train_from_features(&features, &labels, 3, 1, 7, &[0])
            .expect("tree should split 1-ULP features");
        assert_eq!(tree.node_count(), 3);
        assert_eq!(tree.predict_features(&f_left), DiagnosticClass::ParseSyntax);
        assert_eq!(
            tree.predict_features(&f_right),
            DiagnosticClass::TypeMismatch
        );
    }

    #[test]
    fn max_nodes_per_tree_is_strictly_enforced() {
        let samples = sample_diagnostics();
        for cap in [1usize, 2, 3, 5, 11, MAX_NODES_PER_TREE] {
            let config = ForestConfig {
                num_trees: 4,
                max_depth: MAX_TREE_DEPTH,
                min_samples_leaf: 1,
                max_nodes_per_tree: cap,
                seed: 42,
            };
            let forest = ErrorOracleForest::train(&samples, &config).expect("train should succeed");
            assert!(
                forest.max_tree_nodes() <= cap,
                "max_tree_nodes {} exceeded cap {}",
                forest.max_tree_nodes(),
                cap
            );
        }

        let bad_config = ForestConfig {
            max_nodes_per_tree: MAX_NODES_PER_TREE + 1,
            ..ForestConfig::default()
        };
        assert!(matches!(
            ErrorOracleForest::train(&samples, &bad_config),
            Err(OracleError::InvalidConfig { .. })
        ));
    }

    #[test]
    fn hostile_inputs_rejected_by_extractor_and_kfold_prevalidation() {
        assert_eq!(extract_features(""), Err(OracleError::EmptyInput));
        assert_eq!(
            extract_features("   \u{0020}  "),
            Err(OracleError::EmptyInput)
        );

        let oversized = "a".repeat(MAX_INPUT_BYTES + 1);
        assert!(matches!(
            extract_features(&oversized),
            Err(OracleError::InputTooLong { .. })
        ));

        // C0 control (NUL, LF), DEL, C1 control, Bidi override (U+202E), isolate (U+2066)
        for bad in [
            "syntax error\u{0000}tail",
            "syntax error\nnext line",
            "syntax error\u{007F}del",
            "syntax error\u{0085}nel",
            "syntax error\u{202E}rtl",
            "syntax error\u{2066}lri",
            "syntax error\u{2028}ls",
        ] {
            assert!(
                matches!(
                    extract_features(bad),
                    Err(OracleError::InvalidCharacter { .. })
                ),
                "expected InvalidCharacter for {bad:?}"
            );
        }

        // evaluate_kfold must validate ALL samples before partitioning/filtering.
        let mut poisoned = sample_diagnostics();
        poisoned.push(Sample::new("bad\u{202E}bidi", DiagnosticClass::ParseSyntax));
        assert!(matches!(
            evaluate_kfold(&poisoned, 5, &ForestConfig::default()),
            Err(OracleError::InvalidCharacter { code_point: 0x202E })
        ));
    }

    #[test]
    fn stratified_kfold_does_not_reset_cursor_across_classes() {
        // 8 classes with 1 sample each, k = 4 -> every fold must get exactly 2 samples
        // (would fail if cursor reset to 0 on each class, which would starve folds 1..3).
        let samples: Vec<Sample> = DiagnosticClass::ALL
            .iter()
            .map(|&c| {
                sample_diagnostics()
                    .into_iter()
                    .find(|s| s.label == c)
                    .expect("class present")
            })
            .collect();
        let report = evaluate_kfold(&samples, 4, &ForestConfig::default())
            .expect("global round-robin keeps all 4 folds non-empty");
        assert_eq!(report.total_samples, 8);
        assert_eq!(report.fold_accuracies.len(), 4);
    }

    #[test]
    fn json_renderer_escapes_control_and_bidi_and_enforces_byte_cap() {
        let advice = DiagnosticAdvice {
            message:
                "quote\"slash\\c0\u{0001}del\u{007F}c1\u{0085}ls\u{2028}ps\u{2029}bidi\u{202E}"
                    .to_owned(),
            predicted_class: DiagnosticClass::ParseSyntax,
            confidence: 0.875,
            fix_hint: DiagnosticClass::ParseSyntax.fix_hint(),
            class_votes: [7, 1, 0, 0, 0, 0, 0, 0],
        };

        let rendered = render_advice_json(&advice).expect("JSON rendering should succeed");
        assert!(rendered.contains("\\\""));
        assert!(rendered.contains("\\\\"));
        assert!(rendered.contains("\\u0001"));
        assert!(rendered.contains("\\u007f"));
        assert!(rendered.contains("\\u0085"));
        assert!(rendered.contains("\\u2028"));
        assert!(rendered.contains("\\u2029"));
        assert!(rendered.contains("\\u202e"));
        assert!(!rendered.chars().any(is_forbidden_char));

        // Strict incremental cap enforcement: cap = rendered.len() - 1 must fail.
        let tight_limit = rendered.len() - 1;
        assert_eq!(
            render_advice_json_with_limit(&advice, tight_limit),
            Err(OracleError::ReportTooLarge { limit: tight_limit })
        );
        assert!(render_advice_json_with_limit(&advice, rendered.len()).is_ok());

        // CV report cap enforcement inside sample_advice must report the full max_bytes limit.
        let (report, _) = verify_sample_oracle().expect("verify_sample_oracle passes");
        let single_advice = vec![advice];
        let full_with_single =
            render_cv_report_json(&report, &single_advice).expect("full report fits");
        let inner_limit = full_with_single.len() - 25;
        assert_eq!(
            render_cv_report_json_with_limit(&report, &single_advice, inner_limit),
            Err(OracleError::ReportTooLarge { limit: inner_limit })
        );
    }

    #[test]
    fn verify_sample_oracle_passes_end_to_end() {
        let (report, json) = verify_sample_oracle().expect("verify_sample_oracle should pass");
        assert!(report.accuracy >= MIN_VERIFY_ACCURACY);
        assert!(json.len() <= MAX_REPORT_BYTES);
        assert!(json.contains("\"folds\":5"));
        assert!(json.contains("\"sample_advice\":["));
    }

    #[test]
    fn advises_unseen_diagnostics_without_error_codes_for_all_classes() {
        let samples = sample_diagnostics();
        let forest =
            ErrorOracleForest::train(&samples, &ForestConfig::default()).expect("train succeeds");
        let unseen = [
            (
                "unexpected token '}' before semicolon in expression",
                DiagnosticClass::ParseSyntax,
            ),
            (
                "mismatched types: expected f64 return type, found bool",
                DiagnosticClass::TypeMismatch,
            ),
            (
                "pure function cannot perform ambient io side effect",
                DiagnosticClass::EffectViolation,
            ),
            (
                "proof obligation failed: loop invariant and requires contract not discharged",
                DiagnosticClass::VerificationObligation,
            ),
            (
                "use after move: mutable borrow of moved value violates lifetime",
                DiagnosticClass::BorrowOwnership,
            ),
            (
                "unresolved symbol 'total_sum' not found in scope",
                DiagnosticClass::UndefinedSymbol,
            ),
            (
                "arity mismatch: function takes 3 positional arguments, 1 supplied",
                DiagnosticClass::ArityMismatch,
            ),
            (
                "non-exhaustive match: missing arm for uncovered variant 'Empty'",
                DiagnosticClass::NonExhaustiveMatch,
            ),
        ];
        for (msg, expected) in unseen {
            let advice = forest.advise(msg).expect("advise should succeed");
            assert_eq!(
                advice.predicted_class, expected,
                "misclassified unseen diagnostic: {msg}"
            );
            assert!(advice.confidence > 0.5);
            assert_eq!(advice.fix_hint, expected.fix_hint());
        }
    }

    #[test]
    fn rejects_non_finite_features_and_invalid_kfold_configs() {
        let mut bad_row = [0.0_f32; NUM_FEATURES];
        bad_row[3] = f32::NAN;
        assert_eq!(
            DecisionTree::train_from_features(
                &[bad_row],
                &[DiagnosticClass::ParseSyntax],
                2,
                1,
                5,
                &[0, 3],
            )
            .unwrap_err(),
            OracleError::NonFiniteFeature { index: 3 }
        );

        let bad_advice = DiagnosticAdvice {
            message: "syntax error".to_owned(),
            predicted_class: DiagnosticClass::ParseSyntax,
            confidence: f64::INFINITY,
            fix_hint: DiagnosticClass::ParseSyntax.fix_hint(),
            class_votes: [1, 0, 0, 0, 0, 0, 0, 0],
        };
        assert_eq!(
            render_advice_json(&bad_advice),
            Err(OracleError::NonFiniteFeature { index: 0 })
        );

        let samples = sample_diagnostics();
        assert!(matches!(
            evaluate_kfold(&samples, 1, &ForestConfig::default()),
            Err(OracleError::InvalidConfig { .. })
        ));
        assert!(matches!(
            evaluate_kfold(&samples[..2], 3, &ForestConfig::default()),
            Err(OracleError::InvalidDataset { .. })
        ));
    }

    #[test]
    fn deterministic_tie_breaking_prefers_lowest_class_index() {
        let f = [1.0_f32; NUM_FEATURES];
        let tree = DecisionTree::train_from_features(
            &[f, f],
            &[
                DiagnosticClass::NonExhaustiveMatch,
                DiagnosticClass::TypeMismatch,
            ],
            3,
            1,
            7,
            &[0],
        )
        .expect("identical features form a leaf with deterministic tie-breaking");
        assert_eq!(tree.node_count(), 1);
        assert_eq!(tree.predict_features(&f), DiagnosticClass::TypeMismatch);
    }
}
