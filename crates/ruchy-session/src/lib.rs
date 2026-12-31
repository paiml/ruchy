//! Zero-dependency REPL session export API, literate Markdown converter, and
//! integrity-verified experiment artifacts for Ruchy.
//!
//! Designed as a zero-dependency workspace leaf crate so downstream experiment
//! trackers (such as `entrenar`) can import Ruchy REPL sessions with full cell
//! history, outputs, UTC lineage timestamps, safe literate Markdown export,
//! canonical JSON serialization, and FIPS 180-4 SHA-256 integrity receipts.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod json;
pub mod markdown;
pub mod sha256;
pub mod time;
pub mod validate;

use std::fmt;

/// Canonical schema version stamped on [`ExperimentArtifact`] exports.
pub const ARTIFACT_SCHEMA_VERSION: &str = "ruchy-session/v1";

const RECEIPT_DOMAIN_PREFIX: &[u8] = b"ruchy-session-v1\n";

/// Kind of cell in a [`RuchySession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    /// Executable Ruchy source cell.
    Code,
    /// Explanatory literate Markdown prose cell.
    Markdown,
}

/// Output captured from evaluating a [`CellKind::Code`] cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CellOutput {
    /// Canonical printed result value of the cell.
    Value(String),
    /// Standard output emitted during cell evaluation.
    Stdout(String),
    /// Diagnostic or runtime fault text emitted during cell evaluation.
    Error(String),
}

/// A single cell in a [`RuchySession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Whether this cell is executable code or literate Markdown prose.
    pub kind: CellKind,
    /// Cell source text (Ruchy code or Markdown prose).
    pub source: String,
    /// Optional strict RFC-3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) when the
    /// cell was executed.
    pub executed_at_utc: Option<String>,
    /// Captured outputs in evaluation order (must be empty for Markdown cells).
    pub outputs: Vec<CellOutput>,
}

impl Cell {
    /// Construct a new [`CellKind::Code`] cell.
    #[must_use]
    pub fn code(
        source: impl Into<String>,
        executed_at_utc: Option<String>,
        outputs: Vec<CellOutput>,
    ) -> Self {
        Self {
            kind: CellKind::Code,
            source: source.into(),
            executed_at_utc,
            outputs,
        }
    }

    /// Construct a new [`CellKind::Markdown`] cell with no execution outputs.
    #[must_use]
    pub fn markdown(source: impl Into<String>) -> Self {
        Self {
            kind: CellKind::Markdown,
            source: source.into(),
            executed_at_utc: None,
            outputs: Vec::new(),
        }
    }
}

/// Exportable Ruchy REPL session with cells, outputs, and experiment lineage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuchySession {
    /// Unique identifier for this session (`[A-Za-z0-9._:-]`).
    pub session_id: String,
    /// Strict RFC-3339 UTC start timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    pub started_at_utc: String,
    /// Optional strict RFC-3339 UTC completion timestamp (`>= started_at_utc`).
    pub finished_at_utc: Option<String>,
    /// Optional parent session identifier for experiment lineage chaining.
    pub parent_session_id: Option<String>,
    /// Version string of the Ruchy runtime that produced this session.
    pub ruchy_version: String,
    /// Unique lineage/classification tags (`[A-Za-z0-9._:/-]`).
    pub tags: Vec<String>,
    /// Ordered sequence of code and Markdown cells.
    pub cells: Vec<Cell>,
}

/// Deterministic literate Markdown document exported from a [`RuchySession`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiterateDocument {
    /// Document title derived from the session ID.
    pub title: String,
    /// Rendered literate Markdown body with safe backtick fence escaping.
    pub markdown: String,
    /// Total number of cells rendered.
    pub cell_count: usize,
    /// Number of [`CellKind::Code`] cells rendered.
    pub code_cell_count: usize,
    /// FIPS 180-4 SHA-256 hex digest of the rendered Markdown bytes.
    pub markdown_sha256: String,
}

/// Integrity-verified experiment artifact bundling session data, literate
/// Markdown, and a cryptographic receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExperimentArtifact {
    /// Schema version identifier (must equal [`ARTIFACT_SCHEMA_VERSION`]).
    pub schema_version: String,
    /// Underlying validated session.
    pub session: RuchySession,
    /// Deterministic literate Markdown export of `session`.
    pub literate_markdown: String,
    /// Domain-separated FIPS 180-4 SHA-256 hex receipt over the canonical
    /// session JSON (including all cells, outputs, and lineage metadata).
    pub integrity_sha256: String,
}

/// Errors returned by session validation, export, parsing, or receipt checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// A metadata field failed syntax or invariant validation.
    InvalidField {
        /// Field name.
        field: &'static str,
        /// Human-readable reason.
        reason: &'static str,
    },
    /// A timestamp failed strict RFC-3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`) checks.
    InvalidTimestamp {
        /// Field name.
        field: &'static str,
        /// Offending timestamp string.
        value: String,
        /// Human-readable reason.
        reason: &'static str,
    },
    /// Two timestamps violated chronological monotonicity (`earlier <= later`).
    NonMonotonicTimestamps {
        /// Field expected to be earlier or equal.
        earlier_field: &'static str,
        /// Earlier timestamp string.
        earlier: String,
        /// Field expected to be later or equal.
        later_field: &'static str,
        /// Later timestamp string.
        later: String,
    },
    /// A cell failed semantic validation.
    InvalidCell {
        /// Zero-based cell index.
        index: usize,
        /// Human-readable reason.
        reason: &'static str,
    },
    /// A bounded size or count limit was exceeded.
    LimitExceeded {
        /// Field or structure name.
        field: &'static str,
        /// Observed length or count.
        actual: usize,
        /// Maximum permitted length or count.
        max: usize,
    },
    /// Strict RFC 8259 JSON parsing or schema decoding failed.
    JsonParse {
        /// Byte offset where the error was detected (0 for structural checks).
        offset: usize,
        /// Human-readable reason.
        message: String,
    },
    /// Integrity receipt verification failed (tampered payload or bad digest).
    ReceiptMismatch {
        /// Expected SHA-256 hex digest.
        expected: String,
        /// Computed SHA-256 hex digest.
        actual: String,
    },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidField { field, reason } => {
                write!(f, "invalid session field `{field}`: {reason}")
            }
            Self::InvalidTimestamp {
                field,
                value,
                reason,
            } => write!(f, "invalid UTC timestamp `{field}` = `{value}`: {reason}"),
            Self::NonMonotonicTimestamps {
                earlier_field,
                earlier,
                later_field,
                later,
            } => write!(
                f,
                "non-monotonic timestamps: `{earlier_field}` ({earlier}) > `{later_field}` ({later})"
            ),
            Self::InvalidCell { index, reason } => {
                write!(f, "invalid cell at index {index}: {reason}")
            }
            Self::LimitExceeded { field, actual, max } => {
                write!(f, "limit exceeded for `{field}`: {actual} > {max}")
            }
            Self::JsonParse { offset, message } => {
                write!(f, "JSON parse error at byte {offset}: {message}")
            }
            Self::ReceiptMismatch { expected, actual } => {
                write!(
                    f,
                    "integrity receipt mismatch: expected `{expected}`, computed `{actual}`"
                )
            }
        }
    }
}

impl std::error::Error for SessionError {}

impl RuchySession {
    /// Validate all fields, bounds, calendar timestamps, and lineage invariants.
    pub fn validate(&self) -> Result<(), SessionError> {
        validate::validate_session(self)
    }

    /// Serialize this session into deterministic canonical JSON after validation.
    pub fn to_json(&self) -> Result<String, SessionError> {
        self.validate()?;
        json::encode_session(self)
    }

    /// Parse and validate a [`RuchySession`] from strict RFC 8259 JSON.
    pub fn from_json(input: &str) -> Result<Self, SessionError> {
        json::decode_session(input)
    }

    /// Compute the domain-separated FIPS 180-4 SHA-256 hex receipt covering
    /// the canonical JSON representation of this session and its lineage.
    pub fn integrity_sha256(&self) -> Result<String, SessionError> {
        let canonical = self.to_json()?;
        let mut hasher = sha256::Sha256::new();
        hasher.update(RECEIPT_DOMAIN_PREFIX);
        hasher.update(canonical.as_bytes());
        Ok(hasher.finalize_hex())
    }

    /// Verify that `expected_sha256` is a valid 64-char lowercase hex digest
    /// matching [`Self::integrity_sha256`].
    pub fn verify_receipt(&self, expected_sha256: &str) -> Result<(), SessionError> {
        if !sha256::is_valid_sha256_hex(expected_sha256) {
            return Err(SessionError::InvalidField {
                field: "integrity_sha256",
                reason: "expected 64 lowercase hexadecimal characters",
            });
        }
        let actual = self.integrity_sha256()?;
        if actual != expected_sha256 {
            return Err(SessionError::ReceiptMismatch {
                expected: expected_sha256.to_string(),
                actual,
            });
        }
        Ok(())
    }

    /// Export this session as deterministic literate Markdown with safe
    /// backtick fence escaping.
    pub fn to_literate_markdown(&self) -> Result<String, SessionError> {
        let digest = self.integrity_sha256()?;
        Ok(markdown::render_literate_markdown(self, &digest))
    }

    /// Convert this session into a [`LiterateDocument`].
    pub fn to_literate_document(&self) -> Result<LiterateDocument, SessionError> {
        let md = self.to_literate_markdown()?;
        let markdown_sha256 = sha256::sha256_hex(md.as_bytes());
        let code_cell_count = self
            .cells
            .iter()
            .filter(|c| c.kind == CellKind::Code)
            .count();
        Ok(LiterateDocument {
            title: format!("Ruchy Session {}", self.session_id),
            markdown: md,
            cell_count: self.cells.len(),
            code_cell_count,
            markdown_sha256,
        })
    }

    /// Bundle this session, its literate Markdown export, and its SHA-256
    /// integrity receipt into an [`ExperimentArtifact`].
    pub fn to_experiment_artifact(&self) -> Result<ExperimentArtifact, SessionError> {
        let integrity_sha256 = self.integrity_sha256()?;
        let literate_markdown = markdown::render_literate_markdown(self, &integrity_sha256);
        Ok(ExperimentArtifact {
            schema_version: ARTIFACT_SCHEMA_VERSION.to_string(),
            session: self.clone(),
            literate_markdown,
            integrity_sha256,
        })
    }
}

impl ExperimentArtifact {
    /// Verify schema version, session validity, integrity receipt, and
    /// deterministic literate Markdown parity.
    pub fn verify(&self) -> Result<(), SessionError> {
        if self.schema_version != ARTIFACT_SCHEMA_VERSION {
            return Err(SessionError::InvalidField {
                field: "schema_version",
                reason: "unsupported artifact schema version",
            });
        }
        self.session.verify_receipt(&self.integrity_sha256)?;
        let expected_md = markdown::render_literate_markdown(&self.session, &self.integrity_sha256);
        if self.literate_markdown != expected_md {
            return Err(SessionError::InvalidField {
                field: "literate_markdown",
                reason: "literate_markdown does not match canonical session render",
            });
        }
        Ok(())
    }

    /// Serialize this artifact to canonical JSON after verifying integrity.
    pub fn to_json(&self) -> Result<String, SessionError> {
        self.verify()?;
        json::encode_artifact(self)
    }

    /// Parse and verify an [`ExperimentArtifact`] from strict RFC 8259 JSON.
    pub fn from_json(input: &str) -> Result<Self, SessionError> {
        json::decode_artifact(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_session() -> RuchySession {
        RuchySession {
            session_id: "sess-2026-12-31-001".to_string(),
            started_at_utc: "2026-12-31T00:00:00Z".to_string(),
            finished_at_utc: Some("2026-12-31T00:05:30Z".to_string()),
            parent_session_id: Some("sess-2026-12-30-099".to_string()),
            ruchy_version: "5.22.0".to_string(),
            tags: vec!["exp/baseline".to_string(), "stage:eval".to_string()],
            cells: vec![
                Cell::markdown("Evaluate dot product kernel."),
                Cell::code(
                    "def main : Int := 2 + 2",
                    Some("2026-12-31T00:01:00Z".to_string()),
                    vec![
                        CellOutput::Stdout("running\n".to_string()),
                        CellOutput::Value("4".to_string()),
                    ],
                ),
                Cell::code(
                    "def fail : Int := 1 / 0",
                    Some("2026-12-31T00:02:00Z".to_string()),
                    vec![CellOutput::Error("division by zero".to_string())],
                ),
            ],
        }
    }

    #[test]
    fn json_roundtrip_and_receipt_verification() {
        let session = sample_session();
        let encoded = session.to_json().expect("encode");
        let decoded = RuchySession::from_json(&encoded).expect("decode");
        assert_eq!(decoded, session);

        let receipt = session.integrity_sha256().expect("receipt");
        assert_eq!(receipt.len(), 64);
        assert_eq!(decoded.integrity_sha256().expect("receipt2"), receipt);
        decoded.verify_receipt(&receipt).expect("verify");

        let artifact = session.to_experiment_artifact().expect("artifact");
        let art_json = artifact.to_json().expect("art json");
        let art_decoded = ExperimentArtifact::from_json(&art_json).expect("art decode");
        assert_eq!(art_decoded, artifact);
    }

    #[test]
    fn literate_markdown_escapes_fence_breakout_in_code_and_output() {
        let mut session = sample_session();
        session.cells.push(Cell::code(
            "let doc = \"```ruchy\\nmalicious\\n```\\n````\"",
            Some("2026-12-31T00:03:00Z".to_string()),
            vec![CellOutput::Value("`````\nbreakout attempt".to_string())],
        ));
        let doc = session.to_literate_document().expect("literate doc");
        assert_eq!(doc.cell_count, 4);
        assert_eq!(doc.code_cell_count, 3);
        assert!(doc.markdown.contains("`````ruchy\n"));
        assert!(doc.markdown.contains("``````text\n"));
        // Determinism check
        assert_eq!(
            doc.markdown,
            session.to_literate_markdown().expect("deterministic")
        );
    }

    #[test]
    fn json_escapes_and_surrogate_pair_roundtrip() {
        let mut session = sample_session();
        session.cells[1] = Cell::code("quotes \" \\ \t \n \r \u{0001} 🚀 αβγ", None, Vec::new());
        let encoded = session.to_json().expect("encode");
        let decoded = RuchySession::from_json(&encoded).expect("decode");
        assert_eq!(decoded, session);

        // Surrogate pair for U+1F680 (🚀) = \uD83D\uDE80
        let with_surrogate = encoded.replace('🚀', "\\uD83D\\uDE80");
        let decoded2 = RuchySession::from_json(&with_surrogate).expect("surrogate decode");
        assert_eq!(decoded2, session);
    }

    #[test]
    fn rejects_lone_surrogates_and_unescaped_control_chars() {
        let base = sample_session().to_json().expect("encode");
        let lone_high = base.replace("Evaluate", "Eval\\uD83Duate");
        assert!(matches!(
            RuchySession::from_json(&lone_high),
            Err(SessionError::JsonParse { .. })
        ));
        let lone_low = base.replace("Evaluate", "Eval\\uDE80uate");
        assert!(matches!(
            RuchySession::from_json(&lone_low),
            Err(SessionError::JsonParse { .. })
        ));
        let raw_ctrl = base.replace("Evaluate", "Eval\u{0007}uate");
        assert!(matches!(
            RuchySession::from_json(&raw_ctrl),
            Err(SessionError::JsonParse { .. })
        ));
    }

    #[test]
    fn rejects_duplicate_keys_unknown_fields_and_trailing_garbage() {
        let base = sample_session().to_json().expect("encode");
        let trailing = format!("{base} {{}}");
        assert!(matches!(
            RuchySession::from_json(&trailing),
            Err(SessionError::JsonParse { .. })
        ));

        let unknown = base.replacen('{', "{\"extra\":\"x\",", 1);
        assert!(matches!(
            RuchySession::from_json(&unknown),
            Err(SessionError::JsonParse { .. })
        ));

        let duplicate = base.replacen(
            "\"ruchy_version\":\"5.22.0\"",
            "\"ruchy_version\":\"5.22.0\",\"ruchy_version\":\"5.22.0\"",
            1,
        );
        assert!(matches!(
            RuchySession::from_json(&duplicate),
            Err(SessionError::JsonParse { .. })
        ));
    }

    #[test]
    fn rejects_invalid_calendar_dates_and_non_monotonic_timestamps() {
        let mut bad_date = sample_session();
        bad_date.started_at_utc = "2026-02-30T00:00:00Z".to_string();
        assert!(matches!(
            bad_date.validate(),
            Err(SessionError::InvalidTimestamp { .. })
        ));

        let mut reversed = sample_session();
        reversed.started_at_utc = "2026-12-31T01:00:00Z".to_string();
        reversed.finished_at_utc = Some("2026-12-31T00:59:59Z".to_string());
        assert!(matches!(
            reversed.validate(),
            Err(SessionError::NonMonotonicTimestamps { .. })
        ));

        let mut cell_before_start = sample_session();
        cell_before_start.cells[1].executed_at_utc = Some("2026-12-30T23:59:59Z".to_string());
        assert!(matches!(
            cell_before_start.validate(),
            Err(SessionError::NonMonotonicTimestamps { .. })
        ));

        let mut cell_after_finish = sample_session();
        cell_after_finish.cells[1].executed_at_utc = Some("2026-12-31T00:05:31Z".to_string());
        assert!(matches!(
            cell_after_finish.validate(),
            Err(SessionError::NonMonotonicTimestamps { .. })
        ));
    }

    #[test]
    fn rejects_tampered_receipt_and_tampered_artifact_markdown() {
        let session = sample_session();
        let receipt = session.integrity_sha256().expect("receipt");
        let mut tampered = session.clone();
        tampered.tags.push("tampered".to_string());
        assert!(matches!(
            tampered.verify_receipt(&receipt),
            Err(SessionError::ReceiptMismatch { .. })
        ));

        let mut artifact = session.to_experiment_artifact().expect("artifact");
        artifact.literate_markdown.push_str("\nInjected footer\n");
        assert!(matches!(
            artifact.verify(),
            Err(SessionError::InvalidField {
                field: "literate_markdown",
                ..
            })
        ));
    }

    #[test]
    fn rejects_self_parent_duplicate_tags_and_markdown_outputs() {
        let mut self_parent = sample_session();
        self_parent.parent_session_id = Some(self_parent.session_id.clone());
        assert!(matches!(
            self_parent.validate(),
            Err(SessionError::InvalidField {
                field: "parent_session_id",
                ..
            })
        ));

        let mut dup_tags = sample_session();
        dup_tags.tags = vec!["a".to_string(), "a".to_string()];
        assert!(matches!(
            dup_tags.validate(),
            Err(SessionError::InvalidField { field: "tags", .. })
        ));

        let mut md_out = sample_session();
        md_out.cells[0]
            .outputs
            .push(CellOutput::Value("nope".to_string()));
        assert!(matches!(
            md_out.validate(),
            Err(SessionError::InvalidCell { index: 0, .. })
        ));
    }

    #[test]
    fn empty_and_large_sessions_roundtrip() {
        let empty = RuchySession {
            session_id: "empty-0".to_string(),
            started_at_utc: "2026-01-01T00:00:00Z".to_string(),
            finished_at_utc: None,
            parent_session_id: None,
            ruchy_version: "5.22.0".to_string(),
            tags: Vec::new(),
            cells: Vec::new(),
        };
        let encoded = empty.to_json().expect("empty json");
        assert_eq!(RuchySession::from_json(&encoded).expect("decode"), empty);
        let doc = empty.to_literate_document().expect("empty md");
        assert_eq!(doc.cell_count, 0);
        assert_eq!(doc.code_cell_count, 0);

        let mut large = empty;
        large.session_id = "large-500".to_string();
        for i in 0..500 {
            large.cells.push(Cell::code(
                format!("let x{i} = {i}"),
                Some("2026-01-01T00:00:00Z".to_string()),
                vec![CellOutput::Value(i.to_string())],
            ));
        }
        let encoded = large.to_json().expect("large json");
        let decoded = RuchySession::from_json(&encoded).expect("large decode");
        assert_eq!(decoded.cells.len(), 500);
        assert_eq!(decoded, large);
    }

    #[test]
    fn roundtrips_one_mib_cell_in_linear_time() {
        let mut session = sample_session();
        let big_source = "a".repeat(validate::MAX_SOURCE_BYTES);
        session.cells = vec![Cell::code(
            big_source,
            Some("2026-12-31T00:01:00Z".to_string()),
            Vec::new(),
        )];
        let encoded = session.to_json().expect("1 MiB encode");
        let decoded = RuchySession::from_json(&encoded).expect("1 MiB decode");
        assert_eq!(decoded, session);
    }

    #[test]
    fn rejects_markdown_bypass_vectors_and_allows_math_inequalities() {
        for bad in [
            "Note:\n```ruchy\nlet x = 1",
            "```ruchy\nlet x = 1\n```",
            "~~~\nforever swallowed",
            "x\r~~~",
            "<!--\n~~~\n-->",
            "<pre>",
            "</script>",
            "<?xml version=\"1.0\"?>",
            "[a]: /u \"\n~~~\n\"\n~~~",
            "- ~~~",
        ] {
            let mut s = sample_session();
            s.cells[0] = Cell::markdown(bad);
            assert!(
                matches!(
                    s.validate(),
                    Err(SessionError::InvalidCell { index: 0, .. })
                ),
                "expected rejection for markdown cell: {bad:?}"
            );
        }

        // Plain math inequalities remain accepted in Markdown prose
        let mut ok = sample_session();
        ok.cells[0] = Cell::markdown("Check invariant: x < 5 && y > 3 and a <= b.");
        ok.validate().expect("math inequalities valid");
    }

    #[test]
    fn to_json_enforces_max_json_bytes_under_escape_amplification() {
        // 6 MiB of '\u{0001}' passes MAX_TOTAL_CONTENT_BYTES (8 MiB),
        // but 6x JSON escaping expands it to ~36 MiB > MAX_JSON_BYTES (32 MiB).
        let mut session = sample_session();
        let ctrl_chunk = "\u{0001}".repeat(validate::MAX_SOURCE_BYTES);
        session.cells = (0..6)
            .map(|_| Cell::code(ctrl_chunk.clone(), None, Vec::new()))
            .collect();
        session.validate().expect("under 8 MiB raw content cap");
        assert!(matches!(
            session.to_json(),
            Err(SessionError::LimitExceeded { field: "json", .. })
        ));
    }

    #[test]
    fn rejects_total_outputs_cap() {
        let mut session = sample_session();
        let outputs: Vec<CellOutput> = (0..200).map(|_| CellOutput::Value(String::new())).collect();
        session.cells = (0..51)
            .map(|_| Cell::code("1", None, outputs.clone()))
            .collect();
        assert!(matches!(
            session.validate(),
            Err(SessionError::LimitExceeded {
                field: "session.total_outputs",
                ..
            })
        ));
    }

    #[test]
    fn rejects_markdown_executed_at_and_total_content_cap() {
        let mut md_ts = sample_session();
        md_ts.cells[0].executed_at_utc = Some("2026-12-31T00:01:00Z".to_string());
        assert!(matches!(
            md_ts.validate(),
            Err(SessionError::InvalidCell { index: 0, .. })
        ));

        let mut too_big = sample_session();
        too_big.cells = (0..9)
            .map(|_| Cell::code("x".repeat(validate::MAX_SOURCE_BYTES), None, Vec::new()))
            .collect();
        assert!(matches!(
            too_big.validate(),
            Err(SessionError::LimitExceeded {
                field: "session.total_content_bytes",
                ..
            })
        ));
    }

    #[test]
    fn rejects_escaped_duplicate_json_keys() {
        let base = sample_session().to_json().expect("encode");
        let escaped_dup = base.replacen(
            "\"ruchy_version\":\"5.22.0\"",
            "\"ruchy_version\":\"5.22.0\",\"\\u0072uchy_version\":\"5.22.0\"",
            1,
        );
        assert!(matches!(
            RuchySession::from_json(&escaped_dup),
            Err(SessionError::JsonParse { .. })
        ));
    }

    #[test]
    fn rejects_json_dom_node_bomb() {
        let mut bomb = String::from("[");
        for i in 0..65_000 {
            if i > 0 {
                bomb.push(',');
            }
            bomb.push_str("{\"\":\"\"}");
        }
        bomb.push(']');
        assert!(matches!(
            RuchySession::from_json(&bomb),
            Err(SessionError::LimitExceeded {
                field: "json_nodes",
                ..
            })
        ));
    }

    #[test]
    fn experiment_artifact_to_json_enforces_max_json_bytes() {
        // 4 MiB of '\u{0001}' escapes to ~24 MiB in session JSON (passes),
        // but ExperimentArtifact includes both session and literate_markdown
        // (~48 MiB > MAX_JSON_BYTES = 32 MiB) and fails fast.
        let mut session = sample_session();
        let ctrl_chunk = "\u{0001}".repeat(validate::MAX_SOURCE_BYTES);
        session.cells = (0..4)
            .map(|_| Cell::code(ctrl_chunk.clone(), None, Vec::new()))
            .collect();
        let artifact = session.to_experiment_artifact().expect("artifact built");
        assert!(matches!(
            artifact.to_json(),
            Err(SessionError::LimitExceeded { field: "json", .. })
        ));
    }

    #[test]
    fn literate_markdown_separates_metadata_header_with_thematic_break() {
        let mut session = sample_session();
        session.cells[0] = Cell::markdown("- **Integrity SHA-256:** spoofed");
        let md = session.to_literate_markdown().expect("render");
        let header_end = md.find("\n---\n\n").expect("thematic break separator");
        let spoof_pos = md
            .find("- **Integrity SHA-256:** spoofed")
            .expect("cell body");
        assert!(header_end < spoof_pos);
    }
}
