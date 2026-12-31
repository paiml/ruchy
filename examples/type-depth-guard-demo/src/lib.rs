//! Standalone zero-dependency bounded type-expression parser and arena-interned
//! structural size/depth guard for Ruchy (`#717`).
//!
//! All parsing, cycle detection, alias expansion, and canonical formatting are
//! 100% iterative (zero recursion) and enforce hard structural caps before
//! allocating or expanding beyond budget.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::collections::BTreeMap;
use std::fmt;

/// Maximum UTF-8 source length accepted before tokenization (16 KiB).
pub const MAX_INPUT_BYTES: usize = 16_384;

/// Maximum ASCII identifier length in bytes.
pub const MAX_IDENT_BYTES: usize = 64;

/// Maximum number of `type Name = Expr;` alias definitions in a program.
pub const MAX_ALIASES: usize = 64;

/// Maximum arity of `Tuple<...>` or parameter count of `Fn(...) -> ...`.
pub const MAX_TUPLE_ARITY: usize = 16;

/// Maximum structural nesting depth during parsing and alias expansion.
pub const MAX_TYPE_DEPTH: usize = 16;

/// Maximum number of unique interned nodes in the type arena.
pub const MAX_TYPE_NODES: usize = 256;

/// Maximum structural node visits allowed during alias expansion.
pub const MAX_ALIAS_EXPANSION_NODES: usize = 512;

/// Maximum byte length of a canonical RFC 8259 JSON receipt.
pub const MAX_RECEIPT_BYTES: usize = 8_192;

/// Maximum number of tokens allowed per source input.
const MAX_TOKENS: usize = 4_096;

/// Maximum byte length of a formatted canonical type string in a receipt.
const MAX_CANONICAL_TYPE_BYTES: usize = 4_096;

/// Schema version embedded in canonical JSON receipts.
pub const RECEIPT_SCHEMA_VERSION: u32 = 1;

/// Configurable structural guard budget bounded by the crate's hard caps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuardBudget {
    /// Maximum nesting depth during parse and expansion (`1..=MAX_TYPE_DEPTH`).
    pub max_type_depth: usize,
    /// Maximum unique interned arena nodes (`1..=MAX_TYPE_NODES`).
    pub max_type_nodes: usize,
    /// Maximum structural node visits during alias expansion (`1..=MAX_ALIAS_EXPANSION_NODES`).
    pub max_alias_expansion_nodes: usize,
    /// Maximum canonical JSON receipt size in bytes (`1..=MAX_RECEIPT_BYTES`).
    pub max_receipt_bytes: usize,
}

impl Default for GuardBudget {
    fn default() -> Self {
        Self {
            max_type_depth: MAX_TYPE_DEPTH,
            max_type_nodes: MAX_TYPE_NODES,
            max_alias_expansion_nodes: MAX_ALIAS_EXPANSION_NODES,
            max_receipt_bytes: MAX_RECEIPT_BYTES,
        }
    }
}

impl GuardBudget {
    /// Validate that every budget limit is at least `1` and at most its hard cap.
    pub fn validate(&self) -> Result<(), GuardError> {
        if self.max_type_depth == 0 || self.max_type_depth > MAX_TYPE_DEPTH {
            return Err(GuardError::InvalidBudget {
                field: "max_type_depth",
                value: self.max_type_depth,
                max: MAX_TYPE_DEPTH,
            });
        }
        if self.max_type_nodes == 0 || self.max_type_nodes > MAX_TYPE_NODES {
            return Err(GuardError::InvalidBudget {
                field: "max_type_nodes",
                value: self.max_type_nodes,
                max: MAX_TYPE_NODES,
            });
        }
        if self.max_alias_expansion_nodes == 0
            || self.max_alias_expansion_nodes > MAX_ALIAS_EXPANSION_NODES
        {
            return Err(GuardError::InvalidBudget {
                field: "max_alias_expansion_nodes",
                value: self.max_alias_expansion_nodes,
                max: MAX_ALIAS_EXPANSION_NODES,
            });
        }
        if self.max_receipt_bytes == 0 || self.max_receipt_bytes > MAX_RECEIPT_BYTES {
            return Err(GuardError::InvalidBudget {
                field: "max_receipt_bytes",
                value: self.max_receipt_bytes,
                max: MAX_RECEIPT_BYTES,
            });
        }
        Ok(())
    }

    /// Construct a validated guard budget where every limit is at least `1`
    /// and at most the corresponding hard cap.
    pub fn new(
        max_type_depth: usize,
        max_type_nodes: usize,
        max_alias_expansion_nodes: usize,
        max_receipt_bytes: usize,
    ) -> Result<Self, GuardError> {
        let budget = Self {
            max_type_depth,
            max_type_nodes,
            max_alias_expansion_nodes,
            max_receipt_bytes,
        };
        budget.validate()?;
        Ok(budget)
    }
}

/// Errors produced during input validation, parsing, guarding, or receipt emission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardError {
    /// Invalid budget configuration (zero or exceeds hard cap).
    InvalidBudget {
        /// Budget field name.
        field: &'static str,
        /// Supplied value.
        value: usize,
        /// Hard upper bound.
        max: usize,
    },
    /// Input string is empty or contains only whitespace.
    EmptyInput,
    /// Input exceeds `MAX_INPUT_BYTES`.
    InputTooLarge {
        /// Actual byte length.
        bytes: usize,
        /// Maximum allowed byte length.
        max: usize,
    },
    /// Input contains a forbidden C0/DEL/C1/LS/PS/Bidi control code point.
    ForbiddenControlOrBidi {
        /// Byte offset of the offending character.
        offset: usize,
        /// Unicode scalar value (`u32`).
        codepoint: u32,
    },
    /// Identifier fails ASCII `[A-Za-z_][A-Za-z0-9_]*`, length, or keyword rules.
    InvalidIdentifier {
        /// Human-readable reason.
        reason: &'static str,
    },
    /// Unexpected character or malformed token in input.
    InvalidToken {
        /// Byte offset of the offending token.
        offset: usize,
    },
    /// Token count exceeds internal hard cap.
    TooManyTokens {
        /// Maximum allowed token count.
        max: usize,
    },
    /// Syntax error while parsing a type program.
    SyntaxError {
        /// Static description of the syntax mismatch.
        detail: &'static str,
    },
    /// Alias count exceeds `MAX_ALIASES`.
    TooManyAliases {
        /// Maximum allowed alias definitions.
        max: usize,
    },
    /// Duplicate alias definition for the same identifier.
    DuplicateAlias {
        /// Conflicting alias name.
        name: String,
    },
    /// Reference to an undefined alias identifier.
    UnknownAlias {
        /// Referenced alias name.
        name: String,
    },
    /// Tuple or function parameter arity exceeds `MAX_TUPLE_ARITY`.
    ArityExceeded {
        /// Actual arity encountered.
        arity: usize,
        /// Maximum allowed arity.
        max: usize,
    },
    /// Structural nesting depth exceeds `max_type_depth`.
    TypeDepthExceeded {
        /// Depth attempted.
        depth: usize,
        /// Configured maximum depth.
        max: usize,
    },
    /// Unique arena node count exceeds `max_type_nodes`.
    TypeNodesExceeded {
        /// Configured maximum node count.
        max: usize,
    },
    /// Alias expansion structural visits exceed `max_alias_expansion_nodes`.
    ExpansionBudgetExceeded {
        /// Visits reached when aborted.
        visits: usize,
        /// Configured maximum expansion visits.
        max: usize,
    },
    /// Cyclic alias dependency detected.
    CyclicAlias {
        /// Alias name where the cycle was detected.
        name: String,
    },
    /// Canonical JSON receipt or formatted type exceeds byte budget.
    ReceiptTooLarge {
        /// Required byte length (or lower bound).
        bytes: usize,
        /// Maximum allowed byte length.
        max: usize,
    },
    /// Golden scenario verification mismatch.
    GoldenMismatch {
        /// Scenario name.
        scenario: String,
        /// Failure detail.
        detail: String,
    },
}

impl GuardError {
    /// Stable, snake_case machine-readable error code for JSON receipts.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidBudget { .. } => "invalid_budget",
            Self::EmptyInput => "empty_input",
            Self::InputTooLarge { .. } => "input_too_large",
            Self::ForbiddenControlOrBidi { .. } => "forbidden_control_or_bidi",
            Self::InvalidIdentifier { .. } => "invalid_identifier",
            Self::InvalidToken { .. } => "invalid_token",
            Self::TooManyTokens { .. } => "too_many_tokens",
            Self::SyntaxError { .. } => "syntax_error",
            Self::TooManyAliases { .. } => "too_many_aliases",
            Self::DuplicateAlias { .. } => "duplicate_alias",
            Self::UnknownAlias { .. } => "unknown_alias",
            Self::ArityExceeded { .. } => "arity_exceeded",
            Self::TypeDepthExceeded { .. } => "type_depth_exceeded",
            Self::TypeNodesExceeded { .. } => "type_nodes_exceeded",
            Self::ExpansionBudgetExceeded { .. } => "expansion_budget_exceeded",
            Self::CyclicAlias { .. } => "cyclic_alias",
            Self::ReceiptTooLarge { .. } => "receipt_too_large",
            Self::GoldenMismatch { .. } => "golden_mismatch",
        }
    }
}

impl fmt::Display for GuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBudget { field, value, max } => {
                write!(f, "invalid budget for {field}: {value} (allowed 1..={max})")
            }
            Self::EmptyInput => write!(f, "input must not be empty or whitespace-only"),
            Self::InputTooLarge { bytes, max } => {
                write!(f, "input length {bytes} exceeds MAX_INPUT_BYTES ({max})")
            }
            Self::ForbiddenControlOrBidi { offset, codepoint } => {
                write!(
                    f,
                    "forbidden control or Bidi character U+{codepoint:04X} at byte offset {offset}"
                )
            }
            Self::InvalidIdentifier { reason } => write!(f, "invalid identifier: {reason}"),
            Self::InvalidToken { offset } => {
                write!(f, "invalid token at byte offset {offset}")
            }
            Self::TooManyTokens { max } => write!(f, "token count exceeds cap ({max})"),
            Self::SyntaxError { detail } => write!(f, "syntax error: {detail}"),
            Self::TooManyAliases { max } => {
                write!(f, "alias count exceeds MAX_ALIASES ({max})")
            }
            Self::DuplicateAlias { name } => write!(f, "duplicate alias definition: {name}"),
            Self::UnknownAlias { name } => write!(f, "unknown alias reference: {name}"),
            Self::ArityExceeded { arity, max } => {
                write!(f, "arity {arity} exceeds MAX_TUPLE_ARITY ({max})")
            }
            Self::TypeDepthExceeded { depth, max } => {
                write!(f, "type depth {depth} exceeds budget ({max})")
            }
            Self::TypeNodesExceeded { max } => {
                write!(f, "arena type nodes exceed budget ({max})")
            }
            Self::ExpansionBudgetExceeded { visits, max } => {
                write!(f, "alias expansion visits ({visits}) exceed budget ({max})")
            }
            Self::CyclicAlias { name } => write!(f, "cyclic alias detected at {name}"),
            Self::ReceiptTooLarge { bytes, max } => {
                write!(f, "receipt byte length {bytes} exceeds budget ({max})")
            }
            Self::GoldenMismatch { scenario, detail } => {
                write!(f, "golden scenario {scenario} mismatch: {detail}")
            }
        }
    }
}

impl std::error::Error for GuardError {}

/// Opaque handle to an interned [`TypeNode`] inside a [`TypeArena`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeId(u32);

impl TypeId {
    /// Return the zero-based arena index.
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Arena-interned structural type node.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum TypeNode {
    /// Primitive signed integer type `Int`.
    Int,
    /// Primitive floating-point type `Float`.
    Float,
    /// Primitive boolean type `Bool`.
    Bool,
    /// Primitive UTF-8 string type `Str`.
    Str,
    /// Homogeneous vector type `Vec<T>`.
    Vec(TypeId),
    /// Fixed-arity tuple type `Tuple<T1, ..., Tn>`.
    Tuple(Vec<TypeId>),
    /// Function type `Fn(A1, ..., An) -> R`.
    Fn {
        /// Ordered parameter types.
        params: Vec<TypeId>,
        /// Return type.
        ret: TypeId,
    },
    /// Named alias reference resolved during expansion.
    Alias(String),
}

/// Deterministic `BTreeMap`-interned arena of [`TypeNode`] values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeArena {
    nodes: Vec<TypeNode>,
    intern: BTreeMap<TypeNode, TypeId>,
    max_nodes: usize,
}

impl TypeArena {
    /// Create a new empty arena capped at `max_nodes` unique nodes.
    pub fn new(max_nodes: usize) -> Result<Self, GuardError> {
        if max_nodes == 0 || max_nodes > MAX_TYPE_NODES {
            return Err(GuardError::InvalidBudget {
                field: "max_type_nodes",
                value: max_nodes,
                max: MAX_TYPE_NODES,
            });
        }
        Ok(Self {
            nodes: Vec::new(),
            intern: BTreeMap::new(),
            max_nodes,
        })
    }

    fn check_child_id(&self, id: TypeId) -> Result<(), GuardError> {
        if id.index() >= self.nodes.len() {
            return Err(GuardError::SyntaxError {
                detail: "invalid arena TypeId",
            });
        }
        Ok(())
    }

    fn validate_node(&self, node: &TypeNode) -> Result<(), GuardError> {
        match node {
            TypeNode::Int | TypeNode::Float | TypeNode::Bool | TypeNode::Str => Ok(()),
            TypeNode::Vec(inner) => self.check_child_id(*inner),
            TypeNode::Tuple(items) => {
                if items.is_empty() {
                    return Err(GuardError::SyntaxError {
                        detail: "Tuple requires at least one element type",
                    });
                }
                if items.len() > MAX_TUPLE_ARITY {
                    return Err(GuardError::ArityExceeded {
                        arity: items.len(),
                        max: MAX_TUPLE_ARITY,
                    });
                }
                for &item in items {
                    self.check_child_id(item)?;
                }
                Ok(())
            }
            TypeNode::Fn { params, ret } => {
                if params.len() > MAX_TUPLE_ARITY {
                    return Err(GuardError::ArityExceeded {
                        arity: params.len(),
                        max: MAX_TUPLE_ARITY,
                    });
                }
                self.check_child_id(*ret)?;
                for &p in params {
                    self.check_child_id(p)?;
                }
                Ok(())
            }
            TypeNode::Alias(name) => {
                validate_identifier(name)?;
                if is_reserved_keyword(name) {
                    return Err(GuardError::InvalidIdentifier {
                        reason: "alias name cannot be a reserved keyword",
                    });
                }
                Ok(())
            }
        }
    }

    /// Intern `node`, returning its existing [`TypeId`] if already present or
    /// allocating a new slot if within `max_nodes`.
    ///
    /// Enforces arena DAG integrity (all child [`TypeId`]s must already exist
    /// in this arena), `Tuple`/`Fn` arity bounds, and valid alias identifiers
    /// before inserting.
    pub fn intern(&mut self, node: TypeNode) -> Result<TypeId, GuardError> {
        self.validate_node(&node)?;
        if let Some(&id) = self.intern.get(&node) {
            return Ok(id);
        }
        if self.nodes.len() >= self.max_nodes {
            return Err(GuardError::TypeNodesExceeded {
                max: self.max_nodes,
            });
        }
        let id = TypeId(self.nodes.len() as u32);
        self.nodes.push(node.clone());
        self.intern.insert(node, id);
        Ok(id)
    }

    /// Look up a node by its [`TypeId`].
    pub fn get(&self, id: TypeId) -> Option<&TypeNode> {
        self.nodes.get(id.index())
    }

    /// Number of unique interned nodes currently stored in the arena.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns `true` if no nodes have been interned.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
}

/// Parsed type program consisting of alias definitions and a root type expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedProgram {
    /// Arena holding all unique parsed type nodes.
    pub arena: TypeArena,
    /// Ordered alias definitions `(name, target_node)`.
    pub aliases: Vec<(String, TypeId)>,
    /// Root type expression to validate and expand.
    pub root: TypeId,
}

/// Evaluation metrics and outcome serialized into a canonical RFC 8259 JSON receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardReceipt {
    /// Scenario identifier.
    pub scenario: String,
    /// Outcome status (`"accepted"` or `"rejected"`).
    pub status: &'static str,
    /// Machine-readable error code when rejected, or `None` when accepted.
    pub error_code: Option<&'static str>,
    /// Number of unique nodes interned in the arena (0 if rejected before parsing).
    pub arena_nodes: usize,
    /// Number of alias definitions parsed.
    pub alias_count: usize,
    /// Total structural node visits performed during expansion.
    pub expanded_nodes: usize,
    /// Total alias dereferences performed during expansion.
    pub alias_expansions: usize,
    /// Maximum structural nesting depth observed.
    pub max_depth: usize,
    /// Canonical formatted root type when accepted, or `None` when rejected.
    pub canonical_type: Option<String>,
    /// Budget used for this evaluation.
    pub budget: GuardBudget,
}

impl GuardReceipt {
    /// Render this receipt as compact, deterministic RFC 8259 JSON, enforcing
    /// `self.budget.max_receipt_bytes`.
    pub fn to_canonical_json(&self) -> Result<String, GuardError> {
        self.budget.validate()?;
        let mut out = String::new();
        let cap = self.budget.max_receipt_bytes;

        push_checked(&mut out, "{\"schema_version\":", cap)?;
        push_checked(&mut out, &RECEIPT_SCHEMA_VERSION.to_string(), cap)?;
        push_checked(&mut out, ",\"scenario\":", cap)?;
        push_json_string(&mut out, &self.scenario, cap)?;
        push_checked(&mut out, ",\"status\":", cap)?;
        push_json_string(&mut out, self.status, cap)?;
        push_checked(&mut out, ",\"error_code\":", cap)?;
        match self.error_code {
            Some(code) => push_json_string(&mut out, code, cap)?,
            None => push_checked(&mut out, "null", cap)?,
        }
        push_checked(&mut out, ",\"arena_nodes\":", cap)?;
        push_checked(&mut out, &self.arena_nodes.to_string(), cap)?;
        push_checked(&mut out, ",\"alias_count\":", cap)?;
        push_checked(&mut out, &self.alias_count.to_string(), cap)?;
        push_checked(&mut out, ",\"expanded_nodes\":", cap)?;
        push_checked(&mut out, &self.expanded_nodes.to_string(), cap)?;
        push_checked(&mut out, ",\"alias_expansions\":", cap)?;
        push_checked(&mut out, &self.alias_expansions.to_string(), cap)?;
        push_checked(&mut out, ",\"max_depth\":", cap)?;
        push_checked(&mut out, &self.max_depth.to_string(), cap)?;
        push_checked(&mut out, ",\"canonical_type\":", cap)?;
        match &self.canonical_type {
            Some(ty) => push_json_string(&mut out, ty, cap)?,
            None => push_checked(&mut out, "null", cap)?,
        }
        push_checked(&mut out, ",\"budget\":{\"max_type_depth\":", cap)?;
        push_checked(&mut out, &self.budget.max_type_depth.to_string(), cap)?;
        push_checked(&mut out, ",\"max_type_nodes\":", cap)?;
        push_checked(&mut out, &self.budget.max_type_nodes.to_string(), cap)?;
        push_checked(&mut out, ",\"max_alias_expansion_nodes\":", cap)?;
        push_checked(
            &mut out,
            &self.budget.max_alias_expansion_nodes.to_string(),
            cap,
        )?;
        push_checked(&mut out, ",\"max_receipt_bytes\":", cap)?;
        push_checked(&mut out, &self.budget.max_receipt_bytes.to_string(), cap)?;
        push_checked(&mut out, "}}", cap)?;

        Ok(out)
    }

    /// Compute the pure-Rust FIPS 180-4 SHA-256 hex digest of the canonical JSON receipt.
    pub fn sha256_hex(&self) -> Result<String, GuardError> {
        let json = self.to_canonical_json()?;
        Ok(sha256_hex(json.as_bytes()))
    }
}

/// Golden scenario definition with expected verdict and frozen SHA-256 receipt digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenScenario {
    /// Strict ASCII scenario identifier.
    pub name: &'static str,
    /// Type program source text.
    pub source: &'static str,
    /// Expected outcome status (`"accepted"` or `"rejected"`).
    pub expected_status: &'static str,
    /// Expected error code when rejected, or `None` when accepted.
    pub expected_error_code: Option<&'static str>,
    /// Frozen lowercase 64-hex-character SHA-256 digest of the canonical JSON receipt.
    pub expected_sha256_hex: &'static str,
}

/// Verification summary for a single golden scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioDigest {
    /// Scenario identifier.
    pub scenario: String,
    /// Observed status (`"accepted"` or `"rejected"`).
    pub status: &'static str,
    /// Canonical JSON receipt byte length.
    pub receipt_bytes: usize,
    /// Lowercase hex SHA-256 digest of the canonical JSON receipt.
    pub sha256_hex: String,
}

/// Returns `true` if `ch` is a forbidden C0/DEL/C1/LS/PS/Bidi control character.
fn is_forbidden_control_or_bidi(ch: char) -> bool {
    let cp = ch as u32;
    // C0 controls except HT (0x09) and LF (0x0A)
    if cp <= 0x1F && cp != 0x09 && cp != 0x0A {
        return true;
    }
    // DEL (0x7F) and C1 controls (0x80..=0x9F)
    if (0x7F..=0x9F).contains(&cp) {
        return true;
    }
    // Unicode Line Separator (U+2028) and Paragraph Separator (U+2029)
    if cp == 0x2028 || cp == 0x2029 {
        return true;
    }
    // Unicode Bidi control characters
    matches!(
        cp,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

/// Validate raw source text before tokenization or allocation.
///
/// Rejects empty/whitespace-only inputs, inputs exceeding `MAX_INPUT_BYTES`,
/// and any C0 (except `\t`/`\n`), DEL, C1, LS, PS, or Bidi control character.
pub fn validate_source_text(input: &str) -> Result<(), GuardError> {
    if input.len() > MAX_INPUT_BYTES {
        return Err(GuardError::InputTooLarge {
            bytes: input.len(),
            max: MAX_INPUT_BYTES,
        });
    }
    let mut saw_non_ws = false;
    for (offset, ch) in input.char_indices() {
        if is_forbidden_control_or_bidi(ch) {
            return Err(GuardError::ForbiddenControlOrBidi {
                offset,
                codepoint: ch as u32,
            });
        }
        if !matches!(ch, ' ' | '\t' | '\n') {
            saw_non_ws = true;
        }
    }
    if !saw_non_ws {
        return Err(GuardError::EmptyInput);
    }
    Ok(())
}

/// Returns `true` if `ident` is a reserved grammar keyword.
fn is_reserved_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "Int" | "Float" | "Bool" | "Str" | "Vec" | "Tuple" | "Fn" | "type"
    )
}

/// Validate a strict ASCII identifier (`[A-Za-z_][A-Za-z0-9_]*`, `1..=MAX_IDENT_BYTES`).
pub fn validate_identifier(ident: &str) -> Result<(), GuardError> {
    if ident.is_empty() {
        return Err(GuardError::InvalidIdentifier {
            reason: "identifier must not be empty",
        });
    }
    if ident.len() > MAX_IDENT_BYTES {
        return Err(GuardError::InvalidIdentifier {
            reason: "identifier exceeds MAX_IDENT_BYTES",
        });
    }
    let bytes = ident.as_bytes();
    if !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return Err(GuardError::InvalidIdentifier {
            reason: "identifier must start with ASCII letter or underscore",
        });
    }
    for &b in &bytes[1..] {
        if !(b.is_ascii_alphanumeric() || b == b'_') {
            return Err(GuardError::InvalidIdentifier {
                reason: "identifier must contain only ASCII alphanumeric or underscore",
            });
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    KwType,
    KwInt,
    KwFloat,
    KwBool,
    KwStr,
    KwVec,
    KwTuple,
    KwFn,
    Ident(String),
    Eq,
    Semi,
    LAngle,
    RAngle,
    LParen,
    RParen,
    Comma,
    Arrow,
}

fn scan_word_token(input: &str, bytes: &[u8], pos: &mut usize) -> Result<Token, GuardError> {
    let start = *pos;
    *pos += 1;
    while *pos < bytes.len() && (bytes[*pos].is_ascii_alphanumeric() || bytes[*pos] == b'_') {
        *pos += 1;
    }
    let word = &input[start..*pos];
    if word.len() > MAX_IDENT_BYTES {
        return Err(GuardError::InvalidIdentifier {
            reason: "identifier exceeds MAX_IDENT_BYTES",
        });
    }
    let tok = match word {
        "type" => Token::KwType,
        "Int" => Token::KwInt,
        "Float" => Token::KwFloat,
        "Bool" => Token::KwBool,
        "Str" => Token::KwStr,
        "Vec" => Token::KwVec,
        "Tuple" => Token::KwTuple,
        "Fn" => Token::KwFn,
        _ => Token::Ident(word.to_string()),
    };
    Ok(tok)
}

fn scan_next_token(input: &str, bytes: &[u8], pos: &mut usize) -> Result<Token, GuardError> {
    let b = bytes[*pos];
    let simple = match b {
        b'=' => Some(Token::Eq),
        b';' => Some(Token::Semi),
        b'<' => Some(Token::LAngle),
        b'>' => Some(Token::RAngle),
        b'(' => Some(Token::LParen),
        b')' => Some(Token::RParen),
        b',' => Some(Token::Comma),
        _ => None,
    };
    if let Some(tok) = simple {
        *pos += 1;
        return Ok(tok);
    }
    if b == b'-' {
        if *pos + 1 < bytes.len() && bytes[*pos + 1] == b'>' {
            *pos += 2;
            return Ok(Token::Arrow);
        }
        return Err(GuardError::InvalidToken { offset: *pos });
    }
    if b.is_ascii_alphabetic() || b == b'_' {
        return scan_word_token(input, bytes, pos);
    }
    Err(GuardError::InvalidToken { offset: *pos })
}

/// Iterative, bounded single-pass tokenizer.
fn tokenize(input: &str) -> Result<Vec<Token>, GuardError> {
    validate_source_text(input)?;
    let bytes = input.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if matches!(bytes[i], b' ' | b'\t' | b'\n') {
            i += 1;
            continue;
        }
        if tokens.len() >= MAX_TOKENS {
            return Err(GuardError::TooManyTokens { max: MAX_TOKENS });
        }
        tokens.push(scan_next_token(input, bytes, &mut i)?);
    }

    if tokens.is_empty() {
        return Err(GuardError::EmptyInput);
    }
    Ok(tokens)
}

enum ParseFrame {
    VecArg,
    TupleArgs { items: Vec<TypeId> },
    FnParams { params: Vec<TypeId> },
    FnReturn { params: Vec<TypeId> },
}

fn check_next_parse_depth(stack_len: usize, budget: GuardBudget) -> Result<(), GuardError> {
    let next_depth = stack_len + 2;
    if next_depth > budget.max_type_depth {
        return Err(GuardError::TypeDepthExceeded {
            depth: next_depth,
            max: budget.max_type_depth,
        });
    }
    Ok(())
}

fn expect_token(
    tokens: &[Token],
    pos: &mut usize,
    expected: &Token,
    detail: &'static str,
) -> Result<(), GuardError> {
    if tokens.get(*pos) != Some(expected) {
        return Err(GuardError::SyntaxError { detail });
    }
    *pos += 1;
    Ok(())
}

fn open_vec_frame(
    tokens: &[Token],
    pos: &mut usize,
    stack: &mut Vec<ParseFrame>,
    budget: GuardBudget,
) -> Result<(), GuardError> {
    check_next_parse_depth(stack.len(), budget)?;
    *pos += 1;
    expect_token(tokens, pos, &Token::LAngle, "expected '<' after Vec")?;
    stack.push(ParseFrame::VecArg);
    Ok(())
}

fn open_tuple_frame(
    tokens: &[Token],
    pos: &mut usize,
    stack: &mut Vec<ParseFrame>,
    budget: GuardBudget,
) -> Result<(), GuardError> {
    check_next_parse_depth(stack.len(), budget)?;
    *pos += 1;
    expect_token(tokens, pos, &Token::LAngle, "expected '<' after Tuple")?;
    if matches!(tokens.get(*pos), Some(Token::RAngle)) {
        return Err(GuardError::SyntaxError {
            detail: "Tuple requires at least one element type",
        });
    }
    stack.push(ParseFrame::TupleArgs { items: Vec::new() });
    Ok(())
}

fn open_fn_frame(
    tokens: &[Token],
    pos: &mut usize,
    stack: &mut Vec<ParseFrame>,
    budget: GuardBudget,
) -> Result<(), GuardError> {
    check_next_parse_depth(stack.len(), budget)?;
    *pos += 1;
    expect_token(tokens, pos, &Token::LParen, "expected '(' after Fn")?;
    if matches!(tokens.get(*pos), Some(Token::RParen)) {
        *pos += 1;
        expect_token(tokens, pos, &Token::Arrow, "expected '->' after Fn()")?;
        stack.push(ParseFrame::FnReturn { params: Vec::new() });
    } else {
        stack.push(ParseFrame::FnParams { params: Vec::new() });
    }
    Ok(())
}

fn parse_type_start(
    tokens: &[Token],
    pos: &mut usize,
    arena: &mut TypeArena,
    stack: &mut Vec<ParseFrame>,
    budget: GuardBudget,
) -> Result<Option<TypeId>, GuardError> {
    let Some(tok) = tokens.get(*pos) else {
        return Err(GuardError::SyntaxError {
            detail: "unexpected end of input while expecting type expression",
        });
    };
    let leaf = match tok {
        Token::KwInt => Some(TypeNode::Int),
        Token::KwFloat => Some(TypeNode::Float),
        Token::KwBool => Some(TypeNode::Bool),
        Token::KwStr => Some(TypeNode::Str),
        Token::Ident(name) => Some(TypeNode::Alias(name.clone())),
        _ => None,
    };
    if let Some(node) = leaf {
        *pos += 1;
        return Ok(Some(arena.intern(node)?));
    }
    match tok {
        Token::KwVec => open_vec_frame(tokens, pos, stack, budget)?,
        Token::KwTuple => open_tuple_frame(tokens, pos, stack, budget)?,
        Token::KwFn => open_fn_frame(tokens, pos, stack, budget)?,
        _ => {
            return Err(GuardError::SyntaxError {
                detail: "unexpected token where type expression was expected",
            });
        }
    }
    Ok(None)
}

fn reduce_tuple_frame(
    mut items: Vec<TypeId>,
    child: TypeId,
    tokens: &[Token],
    pos: &mut usize,
    arena: &mut TypeArena,
    stack: &mut Vec<ParseFrame>,
) -> Result<Option<TypeId>, GuardError> {
    if items.len() >= MAX_TUPLE_ARITY {
        return Err(GuardError::ArityExceeded {
            arity: items.len() + 1,
            max: MAX_TUPLE_ARITY,
        });
    }
    items.push(child);
    match tokens.get(*pos) {
        Some(Token::Comma) => {
            *pos += 1;
            stack.push(ParseFrame::TupleArgs { items });
            Ok(None)
        }
        Some(Token::RAngle) => {
            *pos += 1;
            Ok(Some(arena.intern(TypeNode::Tuple(items))?))
        }
        _ => Err(GuardError::SyntaxError {
            detail: "expected ',' or '>' inside Tuple<...>",
        }),
    }
}

fn reduce_fn_params_frame(
    mut params: Vec<TypeId>,
    child: TypeId,
    tokens: &[Token],
    pos: &mut usize,
    stack: &mut Vec<ParseFrame>,
) -> Result<(), GuardError> {
    if params.len() >= MAX_TUPLE_ARITY {
        return Err(GuardError::ArityExceeded {
            arity: params.len() + 1,
            max: MAX_TUPLE_ARITY,
        });
    }
    params.push(child);
    match tokens.get(*pos) {
        Some(Token::Comma) => {
            *pos += 1;
            stack.push(ParseFrame::FnParams { params });
            Ok(())
        }
        Some(Token::RParen) => {
            *pos += 1;
            expect_token(
                tokens,
                pos,
                &Token::Arrow,
                "expected '->' after Fn(...) parameters",
            )?;
            stack.push(ParseFrame::FnReturn { params });
            Ok(())
        }
        _ => Err(GuardError::SyntaxError {
            detail: "expected ',' or ')' inside Fn(...)",
        }),
    }
}

fn reduce_parse_frame(
    frame: ParseFrame,
    child: TypeId,
    tokens: &[Token],
    pos: &mut usize,
    arena: &mut TypeArena,
    stack: &mut Vec<ParseFrame>,
) -> Result<Option<TypeId>, GuardError> {
    match frame {
        ParseFrame::VecArg => {
            expect_token(tokens, pos, &Token::RAngle, "expected '>' closing Vec<T>")?;
            Ok(Some(arena.intern(TypeNode::Vec(child))?))
        }
        ParseFrame::TupleArgs { items } => {
            reduce_tuple_frame(items, child, tokens, pos, arena, stack)
        }
        ParseFrame::FnParams { params } => {
            reduce_fn_params_frame(params, child, tokens, pos, stack)?;
            Ok(None)
        }
        ParseFrame::FnReturn { params } => {
            Ok(Some(arena.intern(TypeNode::Fn { params, ret: child })?))
        }
    }
}

/// Iteratively parse a single type expression starting at `*pos` using an
/// explicit heap frame stack bounded by `budget.max_type_depth`.
fn parse_type_expr(
    tokens: &[Token],
    pos: &mut usize,
    arena: &mut TypeArena,
    budget: GuardBudget,
) -> Result<TypeId, GuardError> {
    let mut stack: Vec<ParseFrame> = Vec::new();
    let mut completed: Option<TypeId> = None;

    loop {
        if let Some(child) = completed.take() {
            let Some(frame) = stack.pop() else {
                return Ok(child);
            };
            completed = reduce_parse_frame(frame, child, tokens, pos, arena, &mut stack)?;
        } else {
            completed = parse_type_start(tokens, pos, arena, &mut stack, budget)?;
        }
    }
}

fn parse_alias_def(
    tokens: &[Token],
    pos: &mut usize,
    arena: &mut TypeArena,
    alias_names: &mut BTreeMap<String, usize>,
    alias_count: usize,
    budget: GuardBudget,
) -> Result<(String, TypeId), GuardError> {
    if alias_count >= MAX_ALIASES {
        return Err(GuardError::TooManyAliases { max: MAX_ALIASES });
    }
    *pos += 1;
    let alias_name = match tokens.get(*pos) {
        Some(Token::Ident(name)) => {
            validate_identifier(name)?;
            if is_reserved_keyword(name) {
                return Err(GuardError::InvalidIdentifier {
                    reason: "alias name cannot be a reserved keyword",
                });
            }
            name.clone()
        }
        _ => {
            return Err(GuardError::InvalidIdentifier {
                reason: "expected non-keyword identifier after 'type'",
            });
        }
    };
    if alias_names.contains_key(&alias_name) {
        return Err(GuardError::DuplicateAlias { name: alias_name });
    }
    *pos += 1;
    expect_token(tokens, pos, &Token::Eq, "expected '=' after alias name")?;
    let rhs = parse_type_expr(tokens, pos, arena, budget)?;
    expect_token(
        tokens,
        pos,
        &Token::Semi,
        "expected ';' terminating alias definition",
    )?;
    alias_names.insert(alias_name.clone(), alias_count);
    Ok((alias_name, rhs))
}

/// Iteratively parse a full type program (`type Name = Expr;` aliases followed by
/// a root type expression) under `budget`.
pub fn parse_program(input: &str, budget: GuardBudget) -> Result<ParsedProgram, GuardError> {
    budget.validate()?;
    let tokens = tokenize(input)?;
    let mut arena = TypeArena::new(budget.max_type_nodes)?;
    let mut aliases: Vec<(String, TypeId)> = Vec::new();
    let mut alias_names: BTreeMap<String, usize> = BTreeMap::new();
    let mut pos = 0;

    while matches!(tokens.get(pos), Some(Token::KwType)) {
        let entry = parse_alias_def(
            &tokens,
            &mut pos,
            &mut arena,
            &mut alias_names,
            aliases.len(),
            budget,
        )?;
        aliases.push(entry);
    }

    let root = parse_type_expr(&tokens, &mut pos, &mut arena, budget)?;
    if matches!(tokens.get(pos), Some(Token::Semi)) {
        pos += 1;
    }
    if pos != tokens.len() {
        return Err(GuardError::SyntaxError {
            detail: "unexpected trailing tokens after root type expression",
        });
    }

    Ok(ParsedProgram {
        arena,
        aliases,
        root,
    })
}

/// Summary statistics from iterative alias cycle detection and structural expansion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpansionMetrics {
    /// Total structural node visits during root expansion.
    pub expanded_nodes: usize,
    /// Total alias dereferences performed during root expansion.
    pub alias_expansions: usize,
    /// Maximum structural nesting depth reached during root expansion.
    pub max_depth: usize,
}

fn collect_rhs_alias_deps(
    arena: &TypeArena,
    rhs: TypeId,
    alias_map: &BTreeMap<&str, usize>,
) -> Result<Vec<usize>, GuardError> {
    let mut adj = Vec::new();
    let mut work = vec![rhs];
    let mut seen = vec![false; arena.len()];
    while let Some(id) = work.pop() {
        let idx = id.index();
        if idx >= seen.len() {
            return Err(GuardError::SyntaxError {
                detail: "invalid arena TypeId",
            });
        }
        if seen[idx] {
            continue;
        }
        seen[idx] = true;
        let Some(node) = arena.get(id) else {
            continue;
        };
        match node {
            TypeNode::Int | TypeNode::Float | TypeNode::Bool | TypeNode::Str => {}
            TypeNode::Vec(inner) => work.push(*inner),
            TypeNode::Tuple(items) => work.extend(items.iter().copied()),
            TypeNode::Fn { params, ret } => {
                work.push(*ret);
                work.extend(params.iter().copied());
            }
            TypeNode::Alias(target) => {
                let Some(&target_idx) = alias_map.get(target.as_str()) else {
                    return Err(GuardError::UnknownAlias {
                        name: target.clone(),
                    });
                };
                adj.push(target_idx);
            }
        }
    }
    Ok(adj)
}

fn dfs_check_cycle(
    start: usize,
    deps: &[Vec<usize>],
    aliases: &[(String, TypeId)],
    color: &mut [u8],
) -> Result<(), GuardError> {
    color[start] = 1;
    let mut stack = vec![(start, 0usize)];
    while let Some((u, next_edge)) = stack.pop() {
        if next_edge >= deps[u].len() {
            color[u] = 2;
            continue;
        }
        stack.push((u, next_edge + 1));
        let v = deps[u][next_edge];
        if color[v] == 1 {
            return Err(GuardError::CyclicAlias {
                name: aliases[v].0.clone(),
            });
        }
        if color[v] == 0 {
            color[v] = 1;
            stack.push((v, 0));
        }
    }
    Ok(())
}

/// Iteratively verify that no alias definition participates in a dependency cycle
/// (even if unreachable from the root) and that all alias references exist.
fn check_all_aliases_acyclic(program: &ParsedProgram) -> Result<(), GuardError> {
    if program.aliases.len() > MAX_ALIASES {
        return Err(GuardError::TooManyAliases { max: MAX_ALIASES });
    }
    let mut alias_map: BTreeMap<&str, usize> = BTreeMap::new();
    for (idx, (name, _)) in program.aliases.iter().enumerate() {
        validate_identifier(name)?;
        if is_reserved_keyword(name) {
            return Err(GuardError::InvalidIdentifier {
                reason: "alias name cannot be a reserved keyword",
            });
        }
        if alias_map.insert(name.as_str(), idx).is_some() {
            return Err(GuardError::DuplicateAlias { name: name.clone() });
        }
    }

    let mut deps: Vec<Vec<usize>> = Vec::with_capacity(program.aliases.len());
    for (_, rhs) in &program.aliases {
        deps.push(collect_rhs_alias_deps(&program.arena, *rhs, &alias_map)?);
    }

    let mut color = vec![0u8; program.aliases.len()];
    for start in 0..program.aliases.len() {
        if color[start] == 0 {
            dfs_check_cycle(start, &deps, &program.aliases, &mut color)?;
        }
    }
    Ok(())
}

enum ExpandFrame {
    Enter { id: TypeId, depth: usize },
    ExitAlias { alias_idx: usize },
}

struct ExpandState {
    active_aliases: Vec<bool>,
    stack: Vec<ExpandFrame>,
    expanded_nodes: usize,
    alias_expansions: usize,
    max_depth: usize,
    budget: GuardBudget,
}

impl ExpandState {
    fn record_visit(&mut self, is_alias: bool, depth: usize) -> Result<(), GuardError> {
        if is_alias {
            self.alias_expansions += 1;
        } else {
            self.expanded_nodes += 1;
            if depth > self.max_depth {
                self.max_depth = depth;
            }
        }
        let total = self.expanded_nodes.saturating_add(self.alias_expansions);
        if total > self.budget.max_alias_expansion_nodes {
            return Err(GuardError::ExpansionBudgetExceeded {
                visits: total,
                max: self.budget.max_alias_expansion_nodes,
            });
        }
        Ok(())
    }

    fn push_child(&mut self, id: TypeId, next_depth: usize) -> Result<(), GuardError> {
        if next_depth > self.budget.max_type_depth {
            return Err(GuardError::TypeDepthExceeded {
                depth: next_depth,
                max: self.budget.max_type_depth,
            });
        }
        self.stack.push(ExpandFrame::Enter {
            id,
            depth: next_depth,
        });
        Ok(())
    }

    fn enter_node(
        &mut self,
        program: &ParsedProgram,
        alias_map: &BTreeMap<&str, usize>,
        id: TypeId,
        depth: usize,
    ) -> Result<(), GuardError> {
        if depth > self.budget.max_type_depth {
            return Err(GuardError::TypeDepthExceeded {
                depth,
                max: self.budget.max_type_depth,
            });
        }
        let node = program.arena.get(id).ok_or(GuardError::SyntaxError {
            detail: "invalid arena TypeId",
        })?;
        if let TypeNode::Alias(name) = node {
            let Some(&alias_idx) = alias_map.get(name.as_str()) else {
                return Err(GuardError::UnknownAlias { name: name.clone() });
            };
            if self.active_aliases[alias_idx] {
                return Err(GuardError::CyclicAlias { name: name.clone() });
            }
            self.record_visit(true, depth)?;
            self.active_aliases[alias_idx] = true;
            self.stack.push(ExpandFrame::ExitAlias { alias_idx });
            self.stack.push(ExpandFrame::Enter {
                id: program.aliases[alias_idx].1,
                depth,
            });
            return Ok(());
        }

        self.record_visit(false, depth)?;
        let next_depth = depth + 1;
        match node {
            TypeNode::Int | TypeNode::Float | TypeNode::Bool | TypeNode::Str => {}
            TypeNode::Vec(inner) => self.push_child(*inner, next_depth)?,
            TypeNode::Tuple(items) => {
                for &item in items.iter().rev() {
                    self.push_child(item, next_depth)?;
                }
            }
            TypeNode::Fn { params, ret } => {
                self.push_child(*ret, next_depth)?;
                for &p in params.iter().rev() {
                    self.push_child(p, next_depth)?;
                }
            }
            TypeNode::Alias(_) => {}
        }
        Ok(())
    }
}

/// Iteratively expand aliases from `program.root`, enforcing `budget.max_type_depth`,
/// `budget.max_alias_expansion_nodes`, and cycle freedom in `O(budget)` time and memory.
pub fn expand_and_guard(
    program: &ParsedProgram,
    budget: GuardBudget,
) -> Result<ExpansionMetrics, GuardError> {
    budget.validate()?;
    if program.arena.len() > budget.max_type_nodes {
        return Err(GuardError::TypeNodesExceeded {
            max: budget.max_type_nodes,
        });
    }
    check_all_aliases_acyclic(program)?;

    let mut alias_map: BTreeMap<&str, usize> = BTreeMap::new();
    for (idx, (name, _)) in program.aliases.iter().enumerate() {
        alias_map.insert(name.as_str(), idx);
    }

    let mut state = ExpandState {
        active_aliases: vec![false; program.aliases.len()],
        stack: vec![ExpandFrame::Enter {
            id: program.root,
            depth: 1,
        }],
        expanded_nodes: 0,
        alias_expansions: 0,
        max_depth: 0,
        budget,
    };

    while let Some(frame) = state.stack.pop() {
        match frame {
            ExpandFrame::ExitAlias { alias_idx } => state.active_aliases[alias_idx] = false,
            ExpandFrame::Enter { id, depth } => state.enter_node(program, &alias_map, id, depth)?,
        }
    }

    Ok(ExpansionMetrics {
        expanded_nodes: state.expanded_nodes,
        alias_expansions: state.alias_expansions,
        max_depth: state.max_depth,
    })
}

enum FormatOp {
    Node(TypeId),
    Literal(&'static str),
}

fn push_comma_separated_ops(items: &[TypeId], ops: &mut Vec<FormatOp>) {
    for (idx, &item) in items.iter().enumerate().rev() {
        ops.push(FormatOp::Node(item));
        if idx > 0 {
            ops.push(FormatOp::Literal(", "));
        }
    }
}

fn format_type_node(
    program: &ParsedProgram,
    alias_map: &BTreeMap<&str, TypeId>,
    id: TypeId,
    ops: &mut Vec<FormatOp>,
    out: &mut String,
    max_bytes: usize,
) -> Result<(), GuardError> {
    let node = program.arena.get(id).ok_or(GuardError::SyntaxError {
        detail: "invalid arena TypeId",
    })?;
    match node {
        TypeNode::Int => push_checked(out, "Int", max_bytes),
        TypeNode::Float => push_checked(out, "Float", max_bytes),
        TypeNode::Bool => push_checked(out, "Bool", max_bytes),
        TypeNode::Str => push_checked(out, "Str", max_bytes),
        TypeNode::Alias(name) => {
            let Some(&target) = alias_map.get(name.as_str()) else {
                return Err(GuardError::UnknownAlias { name: name.clone() });
            };
            ops.push(FormatOp::Node(target));
            Ok(())
        }
        TypeNode::Vec(inner) => {
            push_checked(out, "Vec<", max_bytes)?;
            ops.push(FormatOp::Literal(">"));
            ops.push(FormatOp::Node(*inner));
            Ok(())
        }
        TypeNode::Tuple(items) => {
            push_checked(out, "Tuple<", max_bytes)?;
            ops.push(FormatOp::Literal(">"));
            push_comma_separated_ops(items, ops);
            Ok(())
        }
        TypeNode::Fn { params, ret } => {
            push_checked(out, "Fn(", max_bytes)?;
            ops.push(FormatOp::Node(*ret));
            ops.push(FormatOp::Literal(") -> "));
            push_comma_separated_ops(params, ops);
            Ok(())
        }
    }
}

/// Iteratively format the expanded canonical type string for `program.root`,
/// capping output length at `max_bytes`.
fn format_expanded_type(program: &ParsedProgram, max_bytes: usize) -> Result<String, GuardError> {
    let mut alias_map: BTreeMap<&str, TypeId> = BTreeMap::new();
    for (name, rhs) in &program.aliases {
        alias_map.insert(name.as_str(), *rhs);
    }

    let mut out = String::new();
    let mut ops = vec![FormatOp::Node(program.root)];

    while let Some(op) = ops.pop() {
        match op {
            FormatOp::Literal(lit) => push_checked(&mut out, lit, max_bytes)?,
            FormatOp::Node(id) => {
                format_type_node(program, &alias_map, id, &mut ops, &mut out, max_bytes)?;
            }
        }
    }

    Ok(out)
}

/// Evaluate `source` under `budget` and return a deterministic [`GuardReceipt`].
///
/// Only scenario-name validation or receipt-size overflow returns `Err`; all
/// type-program rejections are recorded cleanly in `GuardReceipt { status: "rejected", .. }`.
pub fn evaluate_program(
    scenario: &str,
    source: &str,
    budget: GuardBudget,
) -> Result<GuardReceipt, GuardError> {
    validate_identifier(scenario)?;
    budget.validate()?;

    let parsed = match parse_program(source, budget) {
        Ok(p) => p,
        Err(err) => {
            return Ok(GuardReceipt {
                scenario: scenario.to_string(),
                status: "rejected",
                error_code: Some(err.code()),
                arena_nodes: 0,
                alias_count: 0,
                expanded_nodes: 0,
                alias_expansions: 0,
                max_depth: 0,
                canonical_type: None,
                budget,
            });
        }
    };

    let arena_nodes = parsed.arena.len();
    let alias_count = parsed.aliases.len();

    let metrics = match expand_and_guard(&parsed, budget) {
        Ok(m) => m,
        Err(err) => {
            return Ok(GuardReceipt {
                scenario: scenario.to_string(),
                status: "rejected",
                error_code: Some(err.code()),
                arena_nodes,
                alias_count,
                expanded_nodes: 0,
                alias_expansions: 0,
                max_depth: 0,
                canonical_type: None,
                budget,
            });
        }
    };

    let type_cap = MAX_CANONICAL_TYPE_BYTES.min(budget.max_receipt_bytes);
    let canonical_type = match format_expanded_type(&parsed, type_cap) {
        Ok(s) => s,
        Err(err) => {
            return Ok(GuardReceipt {
                scenario: scenario.to_string(),
                status: "rejected",
                error_code: Some(err.code()),
                arena_nodes,
                alias_count,
                expanded_nodes: metrics.expanded_nodes,
                alias_expansions: metrics.alias_expansions,
                max_depth: metrics.max_depth,
                canonical_type: None,
                budget,
            });
        }
    };

    Ok(GuardReceipt {
        scenario: scenario.to_string(),
        status: "accepted",
        error_code: None,
        arena_nodes,
        alias_count,
        expanded_nodes: metrics.expanded_nodes,
        alias_expansions: metrics.alias_expansions,
        max_depth: metrics.max_depth,
        canonical_type: Some(canonical_type),
        budget,
    })
}

fn push_checked(buf: &mut String, s: &str, max_bytes: usize) -> Result<(), GuardError> {
    let needed = buf.len().saturating_add(s.len());
    if needed > max_bytes {
        return Err(GuardError::ReceiptTooLarge {
            bytes: needed,
            max: max_bytes,
        });
    }
    buf.push_str(s);
    Ok(())
}

fn push_json_string(buf: &mut String, s: &str, max_bytes: usize) -> Result<(), GuardError> {
    push_checked(buf, "\"", max_bytes)?;
    for ch in s.chars() {
        match ch {
            '"' => push_checked(buf, "\\\"", max_bytes)?,
            '\\' => push_checked(buf, "\\\\", max_bytes)?,
            '\n' => push_checked(buf, "\\n", max_bytes)?,
            '\r' => push_checked(buf, "\\r", max_bytes)?,
            '\t' => push_checked(buf, "\\t", max_bytes)?,
            c if (c as u32) < 0x20 => {
                let esc = format!("\\u{:04x}", c as u32);
                push_checked(buf, &esc, max_bytes)?;
            }
            c => {
                let mut tmp = [0u8; 4];
                push_checked(buf, c.encode_utf8(&mut tmp), max_bytes)?;
            }
        }
    }
    push_checked(buf, "\"", max_bytes)
}

/// Pure-Rust FIPS 180-4 SHA-256 over `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut offset = 0;
    while offset + 64 <= padded.len() {
        let chunk = &padded[offset..offset + 64];
        offset += 64;
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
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

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Pure-Rust FIPS 180-4 SHA-256 formatted as a 64-character lowercase hex string.
pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// Frozen golden scenarios verifying accepted types, exponential blowup refusal,
/// cyclic alias refusal, and deep nesting refusal.
pub fn golden_scenarios() -> Vec<GoldenScenario> {
    vec![
        GoldenScenario {
            name: "primitive_int",
            source: "Int",
            expected_status: "accepted",
            expected_error_code: None,
            expected_sha256_hex: "61eca871775b3b60776e8490538d6ebde28ef1cc637f90d92fba7d06b71630fc",
        },
        GoldenScenario {
            name: "nested_collections",
            source: "Vec<Tuple<Int, Float, Bool, Str>>",
            expected_status: "accepted",
            expected_error_code: None,
            expected_sha256_hex: "a1c6d680dc0ba024d7954b74992271a0324f6f59c6bf8d8b585e786a75964fb7",
        },
        GoldenScenario {
            name: "higher_order_fn",
            source: "Fn(Vec<Int>, Fn(Str) -> Bool) -> Tuple<Int, Str>",
            expected_status: "accepted",
            expected_error_code: None,
            expected_sha256_hex: "fbba516d840d0a56cfb4f95d08921f796cb817ad2d173e74827246734d57416c",
        },
        GoldenScenario {
            name: "bounded_alias_dag",
            source: "type Pair = Tuple<Int, Float>; type Matrix = Vec<Vec<Pair>>; Fn(Matrix) -> Pair",
            expected_status: "accepted",
            expected_error_code: None,
            expected_sha256_hex: "23deeae584a498286f19066bf975df931203c03f4b556501206d05e704335c92",
        },
        GoldenScenario {
            name: "exponential_blowup_refused",
            source: "type T0 = Int; type T1 = Tuple<T0, T0>; type T2 = Tuple<T1, T1>; type T3 = Tuple<T2, T2>; type T4 = Tuple<T3, T3>; type T5 = Tuple<T4, T4>; type T6 = Tuple<T5, T5>; type T7 = Tuple<T6, T6>; type T8 = Tuple<T7, T7>; type T9 = Tuple<T8, T8>; type T10 = Tuple<T9, T9>; T10",
            expected_status: "rejected",
            expected_error_code: Some("expansion_budget_exceeded"),
            expected_sha256_hex: "ff4fe2437cb2a402e37515790c2bd094701fdad0964e7512fb14daef9a7cd0ac",
        },
        GoldenScenario {
            name: "cyclic_alias_refused",
            source: "type A = Vec<B>; type B = Tuple<Int, A>; A",
            expected_status: "rejected",
            expected_error_code: Some("cyclic_alias"),
            expected_sha256_hex: "05900a403067be19f80775b1ec8c9ac88e21dff063d5b2450e219833b0eb34fa",
        },
        GoldenScenario {
            name: "deep_nesting_refused",
            source: "Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Vec<Int>>>>>>>>>>>>>>>>>>>>",
            expected_status: "rejected",
            expected_error_code: Some("type_depth_exceeded"),
            expected_sha256_hex: "ad77aaa986a5a1ed177e52f5290949b7fe2d291638781c122130adfd3f122f9e",
        },
    ]
}

/// Evaluate all golden scenarios and verify status, error code, and frozen SHA-256 digests.
pub fn verify_all() -> Result<Vec<ScenarioDigest>, GuardError> {
    let budget = GuardBudget::default();
    let scenarios = golden_scenarios();
    let mut results = Vec::with_capacity(scenarios.len());

    for g in scenarios {
        let receipt = evaluate_program(g.name, g.source, budget)?;
        if receipt.status != g.expected_status {
            return Err(GuardError::GoldenMismatch {
                scenario: g.name.to_string(),
                detail: format!(
                    "expected status {}, got {}",
                    g.expected_status, receipt.status
                ),
            });
        }
        if receipt.error_code != g.expected_error_code {
            return Err(GuardError::GoldenMismatch {
                scenario: g.name.to_string(),
                detail: format!(
                    "expected error_code {:?}, got {:?}",
                    g.expected_error_code, receipt.error_code
                ),
            });
        }
        let json = receipt.to_canonical_json()?;
        let digest = sha256_hex(json.as_bytes());
        if digest != g.expected_sha256_hex {
            return Err(GuardError::GoldenMismatch {
                scenario: g.name.to_string(),
                detail: format!("expected sha256 {}, got {}", g.expected_sha256_hex, digest),
            });
        }
        results.push(ScenarioDigest {
            scenario: receipt.scenario,
            status: receipt.status,
            receipt_bytes: json.len(),
            sha256_hex: digest,
        });
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_fips_180_4_vectors() {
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
    fn parses_all_primitive_types() {
        let budget = GuardBudget::default();
        for prim in ["Int", "Float", "Bool", "Str"] {
            let receipt = evaluate_program("prim", prim, budget).expect("receipt");
            assert_eq!(receipt.status, "accepted");
            assert_eq!(receipt.error_code, None);
            assert_eq!(receipt.arena_nodes, 1);
            assert_eq!(receipt.expanded_nodes, 1);
            assert_eq!(receipt.max_depth, 1);
            assert_eq!(receipt.canonical_type.as_deref(), Some(prim));
        }
    }

    #[test]
    fn parses_compound_vec_tuple_and_fn_types() {
        let budget = GuardBudget::default();
        let src = "Fn(Vec<Int>, Tuple<Float, Bool>) -> Fn() -> Str";
        let receipt = evaluate_program("compound", src, budget).expect("receipt");
        assert_eq!(receipt.status, "accepted");
        assert_eq!(
            receipt.canonical_type.as_deref(),
            Some("Fn(Vec<Int>, Tuple<Float, Bool>) -> Fn() -> Str")
        );
        assert_eq!(receipt.max_depth, 3);
    }

    #[test]
    fn arena_interns_duplicate_subtrees() {
        let budget = GuardBudget::default();
        let parsed = parse_program("Tuple<Vec<Int>, Vec<Int>, Vec<Int>>", budget).expect("parse");
        // Unique nodes: Int, Vec<Int>, Tuple<...> => 3 nodes
        assert_eq!(parsed.arena.len(), 3);
        let metrics = expand_and_guard(&parsed, budget).expect("expand");
        // Structural nodes: Tuple + 3 * (Vec + Int) = 7
        assert_eq!(metrics.expanded_nodes, 7);
        assert_eq!(metrics.max_depth, 3);
    }

    #[test]
    fn bounded_alias_doubling_chain_within_budget_succeeds() {
        let budget = GuardBudget::default();
        let src = "type T0 = Int; type T1 = Tuple<T0, T0>; type T2 = Tuple<T1, T1>; type T3 = Tuple<T2, T2>; T3";
        let receipt = evaluate_program("bounded_chain", src, budget).expect("receipt");
        assert_eq!(receipt.status, "accepted");
        assert_eq!(receipt.alias_count, 4);
        // Binary tree of depth 4: 2^4 - 1 = 15 concrete nodes, 1 + 2 + 4 + 8 = 15 alias expansions
        assert_eq!(receipt.expanded_nodes, 15);
        assert_eq!(receipt.alias_expansions, 15);
        assert_eq!(receipt.max_depth, 4);
    }

    #[test]
    fn exponential_blowup_chain_refused_in_bounded_time() {
        let budget = GuardBudget::default();
        // Depth 11 <= MAX_TYPE_DEPTH (16), but 2^11 - 1 = 2047 > MAX_ALIAS_EXPANSION_NODES (512).
        let mut src10 = String::from("type T0 = Int;\n");
        for k in 1..=10 {
            src10.push_str(&format!("type T{k} = Tuple<T{}, T{}>;\n", k - 1, k - 1));
        }
        src10.push_str("T10");
        let receipt10 = evaluate_program("blowup10", &src10, budget).expect("receipt");
        assert_eq!(receipt10.status, "rejected");
        assert_eq!(receipt10.error_code, Some("expansion_budget_exceeded"));
        assert!(receipt10.arena_nodes <= MAX_TYPE_NODES);

        // Depth 31 > MAX_TYPE_DEPTH (16): caught on the first spine before expanding 2^31 nodes.
        let mut src30 = String::from("type T0 = Int;\n");
        for k in 1..=30 {
            src30.push_str(&format!("type T{k} = Tuple<T{}, T{}>;\n", k - 1, k - 1));
        }
        src30.push_str("T30");
        let receipt30 = evaluate_program("blowup30", &src30, budget).expect("receipt");
        assert_eq!(receipt30.status, "rejected");
        assert_eq!(receipt30.error_code, Some("type_depth_exceeded"));
        assert!(receipt30.arena_nodes <= MAX_TYPE_NODES);
    }

    #[test]
    fn rejects_direct_cyclic_alias() {
        let budget = GuardBudget::default();
        let receipt =
            evaluate_program("direct_cycle", "type Loop = Loop; Loop", budget).expect("receipt");
        assert_eq!(receipt.status, "rejected");
        assert_eq!(receipt.error_code, Some("cyclic_alias"));
    }

    #[test]
    fn rejects_mutual_cyclic_alias() {
        let budget = GuardBudget::default();
        let src = "type A = Vec<B>; type B = Fn(A) -> Int; A";
        let receipt = evaluate_program("mutual_cycle", src, budget).expect("receipt");
        assert_eq!(receipt.status, "rejected");
        assert_eq!(receipt.error_code, Some("cyclic_alias"));
    }

    #[test]
    fn rejects_unreachable_cyclic_alias() {
        let budget = GuardBudget::default();
        let src = "type Dead = Tuple<Int, Dead>; Int";
        let receipt = evaluate_program("dead_cycle", src, budget).expect("receipt");
        assert_eq!(receipt.status, "rejected");
        assert_eq!(receipt.error_code, Some("cyclic_alias"));
    }

    #[test]
    fn deep_nesting_refused_iteratively_without_stack_overflow() {
        let budget = GuardBudget::default();
        let depth = 1_000;
        let mut src = String::with_capacity(depth * 5 + 3);
        for _ in 0..depth {
            src.push_str("Vec<");
        }
        src.push_str("Int");
        for _ in 0..depth {
            src.push('>');
        }
        let receipt = evaluate_program("deep1000", &src, budget).expect("receipt");
        assert_eq!(receipt.status, "rejected");
        assert_eq!(receipt.error_code, Some("type_depth_exceeded"));
    }

    #[test]
    fn enforces_max_type_nodes_cap() {
        let budget = GuardBudget::new(16, 4, 512, 8_192).expect("budget");
        // Int, Float, Bool, Str, Tuple<...> = 5 unique nodes > 4
        let receipt =
            evaluate_program("nodes_cap", "Tuple<Int, Float, Bool, Str>", budget).expect("receipt");
        assert_eq!(receipt.status, "rejected");
        assert_eq!(receipt.error_code, Some("type_nodes_exceeded"));
    }

    #[test]
    fn enforces_max_receipt_bytes_cap() {
        let tight = GuardBudget::new(16, 256, 512, 32).expect("budget");
        let receipt = evaluate_program("tight_receipt", "Int", tight).expect("receipt");
        let err = receipt
            .to_canonical_json()
            .expect_err("must exceed 32 bytes");
        assert_eq!(err.code(), "receipt_too_large");
    }

    #[test]
    fn rejects_empty_whitespace_and_oversized_inputs() {
        assert_eq!(validate_source_text(""), Err(GuardError::EmptyInput));
        assert_eq!(
            validate_source_text("   \t\n  "),
            Err(GuardError::EmptyInput)
        );
        let huge = "Int".repeat(MAX_INPUT_BYTES);
        assert!(matches!(
            validate_source_text(&huge),
            Err(GuardError::InputTooLarge { .. })
        ));
    }

    #[test]
    fn rejects_c0_del_c1_ls_ps_and_bidi_controls() {
        let bad_cases = [
            "Int\u{0000}",
            "Int\u{0007}",
            "Int\u{000D}",
            "Int\u{001B}",
            "Int\u{007F}",
            "Int\u{0085}",
            "Int\u{2028}",
            "Int\u{2029}",
            "Int\u{061C}",
            "Int\u{200E}",
            "Int\u{200F}",
            "Int\u{202E}",
            "Int\u{2066}",
            "Int\u{2069}",
        ];
        for bad in bad_cases {
            assert!(
                matches!(
                    validate_source_text(bad),
                    Err(GuardError::ForbiddenControlOrBidi { .. })
                ),
                "expected ForbiddenControlOrBidi for {bad:?}"
            );
        }
    }

    #[test]
    fn rejects_invalid_identifiers_and_reserved_alias_names() {
        assert!(validate_identifier("").is_err());
        assert!(validate_identifier("9abc").is_err());
        assert!(validate_identifier("bad-name").is_err());
        assert!(validate_identifier(&"a".repeat(MAX_IDENT_BYTES + 1)).is_err());

        let budget = GuardBudget::default();
        let receipt =
            evaluate_program("kw_alias", "type Int = Bool; Int", budget).expect("receipt");
        assert_eq!(receipt.status, "rejected");
        assert_eq!(receipt.error_code, Some("invalid_identifier"));
    }

    #[test]
    fn rejects_duplicate_and_unknown_aliases() {
        let budget = GuardBudget::default();
        let dup = evaluate_program("dup", "type A = Int; type A = Bool; A", budget).expect("r");
        assert_eq!(dup.error_code, Some("duplicate_alias"));

        let unk = evaluate_program("unk", "Vec<Missing>", budget).expect("r");
        assert_eq!(unk.error_code, Some("unknown_alias"));
    }

    #[test]
    fn rejects_syntax_errors_and_arity_overflow() {
        let budget = GuardBudget::default();
        for bad in [
            "Tuple<>",
            "Vec<Int",
            "Fn(Int) Int",
            "Int Float",
            "type A = Int",
            "Fn(Int, ) -> Bool",
        ] {
            let r = evaluate_program("syn", bad, budget).expect("receipt");
            assert_eq!(r.status, "rejected", "expected rejection for {bad}");
            assert_eq!(r.error_code, Some("syntax_error"));
        }

        let too_wide = format!("Tuple<{}>", vec!["Int"; MAX_TUPLE_ARITY + 1].join(", "));
        let wide_r = evaluate_program("wide", &too_wide, budget).expect("receipt");
        assert_eq!(wide_r.error_code, Some("arity_exceeded"));
    }

    #[test]
    fn guard_budget_rejects_zero_or_above_hard_caps() {
        assert!(GuardBudget::new(0, 1, 1, 1).is_err());
        assert!(GuardBudget::new(MAX_TYPE_DEPTH + 1, 1, 1, 1).is_err());
        assert!(GuardBudget::new(1, MAX_TYPE_NODES + 1, 1, 1).is_err());
        assert!(GuardBudget::new(1, 1, MAX_ALIAS_EXPANSION_NODES + 1, 1).is_err());
        assert!(GuardBudget::new(1, 1, 1, MAX_RECEIPT_BYTES + 1).is_err());
    }

    #[test]
    fn canonical_json_is_deterministic_and_valid_rfc8259() {
        let budget = GuardBudget::default();
        let r1 = evaluate_program("det", "Vec<Int>", budget).expect("r1");
        let r2 = evaluate_program("det", "  Vec <  Int >  ", budget).expect("r2");
        let j1 = r1.to_canonical_json().expect("j1");
        let j2 = r2.to_canonical_json().expect("j2");
        assert_eq!(j1, j2);
        assert!(j1.starts_with("{\"schema_version\":1,\"scenario\":\"det\""));
        assert!(j1.ends_with("}}"));
        assert_eq!(r1.sha256_hex().expect("h1"), r2.sha256_hex().expect("h2"));
    }

    #[test]
    fn rejects_forged_budget_struct_literals() {
        let oversized = GuardBudget {
            max_type_depth: MAX_TYPE_DEPTH + 10,
            max_type_nodes: MAX_TYPE_NODES,
            max_alias_expansion_nodes: MAX_ALIAS_EXPANSION_NODES + 1000,
            max_receipt_bytes: MAX_RECEIPT_BYTES + 1000,
        };
        assert_eq!(
            parse_program("Int", oversized).unwrap_err().code(),
            "invalid_budget"
        );
        assert_eq!(
            evaluate_program("forged", "Int", oversized)
                .unwrap_err()
                .code(),
            "invalid_budget"
        );

        let zero_depth = GuardBudget {
            max_type_depth: 0,
            ..GuardBudget::default()
        };
        assert_eq!(
            parse_program("Int", zero_depth).unwrap_err().code(),
            "invalid_budget"
        );

        let valid = parse_program("Int", GuardBudget::default()).expect("parse");
        assert_eq!(
            expand_and_guard(&valid, oversized).unwrap_err().code(),
            "invalid_budget"
        );

        let mut receipt = evaluate_program("ok", "Int", GuardBudget::default()).expect("receipt");
        receipt.budget = oversized;
        assert_eq!(
            receipt.to_canonical_json().unwrap_err().code(),
            "invalid_budget"
        );
    }

    #[test]
    fn rejects_cross_arena_type_id_without_panicking() {
        let mut big = TypeArena::new(MAX_TYPE_NODES).expect("arena");
        let _id0 = big.intern(TypeNode::Int).expect("id0");
        let foreign_id = big.intern(TypeNode::Bool).expect("id1");

        let small = TypeArena::new(MAX_TYPE_NODES).expect("small");
        let program = ParsedProgram {
            arena: small,
            aliases: vec![("A".to_string(), foreign_id)],
            root: foreign_id,
        };
        assert_eq!(
            expand_and_guard(&program, GuardBudget::default())
                .unwrap_err()
                .code(),
            "syntax_error"
        );
    }

    #[test]
    fn rejects_duplicate_aliases_in_manual_program() {
        let mut arena = TypeArena::new(MAX_TYPE_NODES).expect("arena");
        let alias_ref = arena.intern(TypeNode::Alias("A".to_string())).expect("ref");
        let int_id = arena.intern(TypeNode::Int).expect("int");
        let program = ParsedProgram {
            arena,
            aliases: vec![("A".to_string(), alias_ref), ("A".to_string(), int_id)],
            root: int_id,
        };
        assert_eq!(
            expand_and_guard(&program, GuardBudget::default())
                .unwrap_err()
                .code(),
            "duplicate_alias"
        );
    }

    #[test]
    fn arena_intern_enforces_dag_arity_and_identifier_invariants() {
        let mut src_arena = TypeArena::new(MAX_TYPE_NODES).expect("src");
        let foreign_zero = src_arena.intern(TypeNode::Int).expect("int");

        let mut arena = TypeArena::new(MAX_TYPE_NODES).expect("arena");
        // Foreign TypeId(0) into empty arena must not create a self-cycle.
        assert_eq!(
            arena
                .intern(TypeNode::Vec(foreign_zero))
                .unwrap_err()
                .code(),
            "syntax_error"
        );
        let int_id = arena.intern(TypeNode::Int).expect("int");
        // Empty tuple and over-wide tuple/fn must be rejected on intern.
        assert_eq!(
            arena.intern(TypeNode::Tuple(vec![])).unwrap_err().code(),
            "syntax_error"
        );
        assert_eq!(
            arena
                .intern(TypeNode::Tuple(vec![int_id; MAX_TUPLE_ARITY + 1]))
                .unwrap_err()
                .code(),
            "arity_exceeded"
        );
        assert_eq!(
            arena
                .intern(TypeNode::Fn {
                    params: vec![int_id; MAX_TUPLE_ARITY + 1],
                    ret: int_id,
                })
                .unwrap_err()
                .code(),
            "arity_exceeded"
        );
        // Invalid or reserved alias name must be rejected on intern.
        assert_eq!(
            arena
                .intern(TypeNode::Alias("Int".to_string()))
                .unwrap_err()
                .code(),
            "invalid_identifier"
        );
        assert_eq!(
            arena
                .intern(TypeNode::Alias("bad-name".to_string()))
                .unwrap_err()
                .code(),
            "invalid_identifier"
        );
    }

    #[test]
    fn expand_and_guard_enforces_tighter_arena_node_budget() {
        let prog = parse_program("Tuple<Int, Float, Bool>", GuardBudget::default()).expect("parse");
        let tight = GuardBudget::new(16, 2, 512, 8_192).expect("budget");
        assert_eq!(
            expand_and_guard(&prog, tight).unwrap_err().code(),
            "type_nodes_exceeded"
        );
    }

    #[test]
    fn verify_all_golden_scenarios_pass() {
        let digests = verify_all().expect("all golden scenarios must match");
        assert_eq!(digests.len(), 7);
    }
}
