//! Canonical JSON serialization and strict RFC 8259 JSON deserialization.

use crate::validate::validate_session;
use crate::{Cell, CellKind, CellOutput, ExperimentArtifact, RuchySession, SessionError};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Maximum accepted JSON payload size in bytes (32 MiB).
pub const MAX_JSON_BYTES: usize = 32 * 1024 * 1024;
/// Maximum number of JSON AST nodes permitted during deserialization.
pub const MAX_JSON_NODES: usize = 128_000;
const MAX_JSON_DEPTH: usize = 32;

/// Serialize a validated [`RuchySession`] into deterministic canonical JSON,
/// enforcing [`MAX_JSON_BYTES`] incrementally for fail-fast roundtrip symmetry
/// with [`decode_session`].
pub(crate) fn encode_session(session: &RuchySession) -> Result<String, SessionError> {
    let mut out = String::new();
    write_session(&mut out, session)?;
    check_json_len(&out)?;
    Ok(out)
}

/// Serialize a validated [`ExperimentArtifact`] into deterministic canonical JSON,
/// enforcing [`MAX_JSON_BYTES`] incrementally for fail-fast roundtrip symmetry
/// with [`decode_artifact`].
pub(crate) fn encode_artifact(artifact: &ExperimentArtifact) -> Result<String, SessionError> {
    let mut out = String::new();
    out.push_str("{\"schema_version\":");
    write_json_str(&mut out, &artifact.schema_version)?;
    out.push_str(",\"integrity_sha256\":");
    write_json_str(&mut out, &artifact.integrity_sha256)?;
    out.push_str(",\"session\":");
    write_session(&mut out, &artifact.session)?;
    out.push_str(",\"literate_markdown\":");
    write_json_str(&mut out, &artifact.literate_markdown)?;
    out.push('}');
    check_json_len(&out)?;
    Ok(out)
}

fn check_json_len(out: &str) -> Result<(), SessionError> {
    if out.len() > MAX_JSON_BYTES {
        return Err(SessionError::LimitExceeded {
            field: "json",
            actual: out.len(),
            max: MAX_JSON_BYTES,
        });
    }
    Ok(())
}

fn write_session(out: &mut String, session: &RuchySession) -> Result<(), SessionError> {
    out.push_str("{\"session_id\":");
    write_json_str(out, &session.session_id)?;
    out.push_str(",\"started_at_utc\":");
    write_json_str(out, &session.started_at_utc)?;
    out.push_str(",\"finished_at_utc\":");
    write_opt_str(out, session.finished_at_utc.as_deref())?;
    out.push_str(",\"parent_session_id\":");
    write_opt_str(out, session.parent_session_id.as_deref())?;
    out.push_str(",\"ruchy_version\":");
    write_json_str(out, &session.ruchy_version)?;
    out.push_str(",\"tags\":[");
    for (i, tag) in session.tags.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_json_str(out, tag)?;
    }
    out.push_str("],\"cells\":[");
    for (i, cell) in session.cells.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_cell(out, cell)?;
    }
    out.push_str("]}");
    check_json_len(out)
}

fn write_cell(out: &mut String, cell: &Cell) -> Result<(), SessionError> {
    out.push_str("{\"kind\":");
    let kind = match cell.kind {
        CellKind::Code => "code",
        CellKind::Markdown => "markdown",
    };
    write_json_str(out, kind)?;
    out.push_str(",\"source\":");
    write_json_str(out, &cell.source)?;
    out.push_str(",\"executed_at_utc\":");
    write_opt_str(out, cell.executed_at_utc.as_deref())?;
    out.push_str(",\"outputs\":[");
    for (i, output) in cell.outputs.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_output(out, output)?;
    }
    out.push_str("]}");
    check_json_len(out)
}

fn write_output(out: &mut String, output: &CellOutput) -> Result<(), SessionError> {
    let (kind, text) = match output {
        CellOutput::Value(s) => ("value", s.as_str()),
        CellOutput::Stdout(s) => ("stdout", s.as_str()),
        CellOutput::Error(s) => ("error", s.as_str()),
    };
    out.push_str("{\"kind\":");
    write_json_str(out, kind)?;
    out.push_str(",\"text\":");
    write_json_str(out, text)?;
    out.push('}');
    check_json_len(out)
}

fn write_opt_str(out: &mut String, value: Option<&str>) -> Result<(), SessionError> {
    match value {
        Some(s) => write_json_str(out, s),
        None => {
            out.push_str("null");
            check_json_len(out)
        }
    }
}

/// Write an RFC 8259 JSON-escaped string literal including surrounding quotes,
/// failing fast if `out` exceeds [`MAX_JSON_BYTES`].
pub(crate) fn write_json_str(out: &mut String, s: &str) -> Result<(), SessionError> {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
        if out.len() > MAX_JSON_BYTES {
            return Err(SessionError::LimitExceeded {
                field: "json",
                actual: out.len(),
                max: MAX_JSON_BYTES,
            });
        }
    }
    out.push('"');
    check_json_len(out)
}

/// Strict RFC 8259 JSON value representation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonValue {
    Null,
    Bool(bool),
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

/// Parse and validate a [`RuchySession`] from strict RFC 8259 JSON.
pub(crate) fn decode_session(input: &str) -> Result<RuchySession, SessionError> {
    let root = parse_json_root(input)?;
    let session = session_from_value(root)?;
    validate_session(&session)?;
    Ok(session)
}

/// Parse and validate an [`ExperimentArtifact`] from strict RFC 8259 JSON.
pub(crate) fn decode_artifact(input: &str) -> Result<ExperimentArtifact, SessionError> {
    let root = parse_json_root(input)?;
    let mut obj = expect_object(root, "artifact")?;
    let schema_version = take_required_string(&mut obj, "schema_version")?;
    let integrity_sha256 = take_required_string(&mut obj, "integrity_sha256")?;
    let session_val = take_required(&mut obj, "session")?;
    let literate_markdown = take_required_string(&mut obj, "literate_markdown")?;
    reject_unknown_keys(&obj, "artifact")?;

    let session = session_from_value(session_val)?;
    validate_session(&session)?;
    let artifact = ExperimentArtifact {
        schema_version,
        session,
        literate_markdown,
        integrity_sha256,
    };
    artifact.verify()?;
    Ok(artifact)
}

fn session_from_value(val: JsonValue) -> Result<RuchySession, SessionError> {
    let mut obj = expect_object(val, "session")?;
    let session_id = take_required_string(&mut obj, "session_id")?;
    let started_at_utc = take_required_string(&mut obj, "started_at_utc")?;
    let finished_at_utc = take_optional_string(&mut obj, "finished_at_utc")?;
    let parent_session_id = take_optional_string(&mut obj, "parent_session_id")?;
    let ruchy_version = take_required_string(&mut obj, "ruchy_version")?;
    let tags_val = take_required(&mut obj, "tags")?;
    let cells_val = take_required(&mut obj, "cells")?;
    reject_unknown_keys(&obj, "session")?;

    let tags_arr = expect_array(tags_val, "tags")?;
    let mut tags = Vec::with_capacity(tags_arr.len());
    for item in tags_arr {
        tags.push(expect_string(item, "tags[]")?);
    }

    let cells_arr = expect_array(cells_val, "cells")?;
    let mut cells = Vec::with_capacity(cells_arr.len());
    for item in cells_arr {
        cells.push(cell_from_value(item)?);
    }

    Ok(RuchySession {
        session_id,
        started_at_utc,
        finished_at_utc,
        parent_session_id,
        ruchy_version,
        tags,
        cells,
    })
}

fn cell_from_value(val: JsonValue) -> Result<Cell, SessionError> {
    let mut obj = expect_object(val, "cell")?;
    let kind_str = take_required_string(&mut obj, "kind")?;
    let source = take_required_string(&mut obj, "source")?;
    let executed_at_utc = take_optional_string(&mut obj, "executed_at_utc")?;
    let outputs_val = take_required(&mut obj, "outputs")?;
    reject_unknown_keys(&obj, "cell")?;

    let kind = match kind_str.as_str() {
        "code" => CellKind::Code,
        "markdown" => CellKind::Markdown,
        other => {
            return Err(SessionError::JsonParse {
                offset: 0,
                message: format!("unknown cell kind `{other}`"),
            });
        }
    };

    let outputs_arr = expect_array(outputs_val, "cell.outputs")?;
    let mut outputs = Vec::with_capacity(outputs_arr.len());
    for item in outputs_arr {
        outputs.push(output_from_value(item)?);
    }

    Ok(Cell {
        kind,
        source,
        executed_at_utc,
        outputs,
    })
}

fn output_from_value(val: JsonValue) -> Result<CellOutput, SessionError> {
    let mut obj = expect_object(val, "cell.output")?;
    let kind_str = take_required_string(&mut obj, "kind")?;
    let text = take_required_string(&mut obj, "text")?;
    reject_unknown_keys(&obj, "cell.output")?;

    match kind_str.as_str() {
        "value" => Ok(CellOutput::Value(text)),
        "stdout" => Ok(CellOutput::Stdout(text)),
        "error" => Ok(CellOutput::Error(text)),
        other => Err(SessionError::JsonParse {
            offset: 0,
            message: format!("unknown output kind `{other}`"),
        }),
    }
}

fn expect_object(
    val: JsonValue,
    context: &str,
) -> Result<BTreeMap<String, JsonValue>, SessionError> {
    match val {
        JsonValue::Object(map) => Ok(map),
        _ => Err(SessionError::JsonParse {
            offset: 0,
            message: format!("expected JSON object for `{context}`"),
        }),
    }
}

fn expect_array(val: JsonValue, context: &str) -> Result<Vec<JsonValue>, SessionError> {
    match val {
        JsonValue::Array(arr) => Ok(arr),
        _ => Err(SessionError::JsonParse {
            offset: 0,
            message: format!("expected JSON array for `{context}`"),
        }),
    }
}

fn expect_string(val: JsonValue, context: &str) -> Result<String, SessionError> {
    match val {
        JsonValue::Str(s) => Ok(s),
        _ => Err(SessionError::JsonParse {
            offset: 0,
            message: format!("expected JSON string for `{context}`"),
        }),
    }
}

fn take_required(
    obj: &mut BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<JsonValue, SessionError> {
    obj.remove(key).ok_or_else(|| SessionError::JsonParse {
        offset: 0,
        message: format!("missing required field `{key}`"),
    })
}

fn take_required_string(
    obj: &mut BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<String, SessionError> {
    let val = take_required(obj, key)?;
    expect_string(val, key)
}

fn take_optional_string(
    obj: &mut BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<Option<String>, SessionError> {
    let val = take_required(obj, key)?;
    match val {
        JsonValue::Null => Ok(None),
        JsonValue::Str(s) => Ok(Some(s)),
        _ => Err(SessionError::JsonParse {
            offset: 0,
            message: format!("expected string or null for `{key}`"),
        }),
    }
}

fn reject_unknown_keys(
    obj: &BTreeMap<String, JsonValue>,
    context: &str,
) -> Result<(), SessionError> {
    if let Some(key) = obj.keys().next() {
        return Err(SessionError::JsonParse {
            offset: 0,
            message: format!("unknown field `{key}` in `{context}`"),
        });
    }
    Ok(())
}

fn parse_json_root(input: &str) -> Result<JsonValue, SessionError> {
    if input.len() > MAX_JSON_BYTES {
        return Err(SessionError::LimitExceeded {
            field: "json",
            actual: input.len(),
            max: MAX_JSON_BYTES,
        });
    }
    let mut parser = Parser {
        input,
        bytes: input.as_bytes(),
        pos: 0,
        depth: 0,
        nodes: 0,
    };
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(SessionError::JsonParse {
            offset: parser.pos,
            message: "trailing non-whitespace characters after JSON root value".to_string(),
        });
    }
    Ok(val)
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
    nodes: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn err(&self, message: impl Into<String>) -> SessionError {
        SessionError::JsonParse {
            offset: self.pos,
            message: message.into(),
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, SessionError> {
        if self.nodes >= MAX_JSON_NODES {
            return Err(SessionError::LimitExceeded {
                field: "json_nodes",
                actual: self.nodes + 1,
                max: MAX_JSON_NODES,
            });
        }
        self.nodes += 1;
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err(self.err("unexpected end of JSON input"));
        };
        match b {
            b'"' => self.parse_string().map(JsonValue::Str),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.expect_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.expect_literal(b"false", JsonValue::Bool(false)),
            b'n' => self.expect_literal(b"null", JsonValue::Null),
            _ => Err(self.err(format!("unexpected byte 0x{b:02x} in JSON value"))),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, SessionError> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(self.err("invalid JSON literal"))
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, SessionError> {
        self.enter_container()?;
        self.pos += 1; // '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.parse_object_entry(&mut map)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => return Err(self.err("expected `,` or `}` in JSON object")),
            }
        }
    }

    fn parse_object_entry(
        &mut self,
        map: &mut BTreeMap<String, JsonValue>,
    ) -> Result<(), SessionError> {
        self.skip_ws();
        if self.peek() != Some(b'"') {
            return Err(self.err("expected string key in JSON object"));
        }
        let key_offset = self.pos;
        let key = self.parse_string()?;
        self.skip_ws();
        if self.peek() != Some(b':') {
            return Err(self.err("expected `:` after JSON object key"));
        }
        self.pos += 1;
        let val = self.parse_value()?;
        if map.insert(key.clone(), val).is_some() {
            return Err(SessionError::JsonParse {
                offset: key_offset,
                message: format!("duplicate key `{key}` in JSON object"),
            });
        }
        Ok(())
    }

    fn parse_array(&mut self) -> Result<JsonValue, SessionError> {
        self.enter_container()?;
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.err("expected `,` or `]` in JSON array")),
            }
        }
    }

    fn enter_container(&mut self) -> Result<(), SessionError> {
        if self.depth >= MAX_JSON_DEPTH {
            return Err(self.err("JSON nesting depth exceeds maximum"));
        }
        self.depth += 1;
        Ok(())
    }

    fn parse_string(&mut self) -> Result<String, SessionError> {
        self.pos += 1; // '"'
        let mut out = String::new();
        let mut chunk_start = self.pos;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'"' => {
                    out.push_str(&self.input[chunk_start..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    out.push_str(&self.input[chunk_start..self.pos]);
                    self.parse_escape(&mut out)?;
                    chunk_start = self.pos;
                }
                0x00..=0x1F => {
                    return Err(self.err("unescaped control character in JSON string"));
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
        Err(self.err("unterminated JSON string"))
    }

    fn parse_escape(&mut self, out: &mut String) -> Result<(), SessionError> {
        self.pos += 1; // '\\'
        let esc = self
            .peek()
            .ok_or_else(|| self.err("unterminated escape sequence"))?;
        self.pos += 1;
        match esc {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{08}'),
            b'f' => out.push('\u{0C}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let code = self.parse_hex4()?;
                let ch = self.decode_unicode_escape(code)?;
                out.push(ch);
            }
            _ => return Err(self.err("invalid JSON escape character")),
        }
        Ok(())
    }

    fn parse_hex4(&mut self) -> Result<u16, SessionError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("truncated \\uXXXX escape"));
        }
        let mut val = 0u16;
        for i in 0..4 {
            let b = self.bytes[self.pos + i];
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(self.err("invalid hex digit in \\uXXXX escape")),
            };
            val = (val << 4) | digit;
        }
        self.pos += 4;
        Ok(val)
    }

    fn decode_unicode_escape(&mut self, first: u16) -> Result<char, SessionError> {
        if (0xD800..=0xDBFF).contains(&first) {
            if !self.bytes[self.pos..].starts_with(b"\\u") {
                return Err(self.err("unpaired high UTF-16 surrogate in \\uXXXX escape"));
            }
            self.pos += 2;
            let second = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(self.err("invalid low UTF-16 surrogate in \\uXXXX escape"));
            }
            let cp = 0x10000 + (((u32::from(first) - 0xD800) << 10) | (u32::from(second) - 0xDC00));
            char::from_u32(cp).ok_or_else(|| self.err("invalid Unicode scalar from surrogate pair"))
        } else if (0xDC00..=0xDFFF).contains(&first) {
            Err(self.err("unexpected lone low UTF-16 surrogate in \\uXXXX escape"))
        } else {
            char::from_u32(u32::from(first)).ok_or_else(|| self.err("invalid Unicode scalar"))
        }
    }
}
