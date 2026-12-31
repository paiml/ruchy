//! Strict structural, calendar, and size validation for [`RuchySession`].

use crate::time::parse_utc_timestamp;
use crate::{Cell, CellKind, CellOutput, RuchySession, SessionError};

/// Maximum number of cells permitted in a single session.
pub const MAX_CELLS: usize = 10_000;
/// Maximum number of outputs permitted on a single cell.
pub const MAX_OUTPUTS_PER_CELL: usize = 256;
/// Maximum source size in bytes for a single cell (1 MiB).
pub const MAX_SOURCE_BYTES: usize = 1_048_576;
/// Maximum text size in bytes for a single cell output (1 MiB).
pub const MAX_OUTPUT_BYTES: usize = 1_048_576;
/// Maximum length in bytes of `session_id` or `parent_session_id`.
pub const MAX_ID_LEN: usize = 128;
/// Maximum length in bytes of `ruchy_version`.
pub const MAX_VERSION_LEN: usize = 64;
/// Maximum number of tags on a session.
pub const MAX_TAGS: usize = 64;
/// Maximum length in bytes of a single tag.
pub const MAX_TAG_LEN: usize = 64;

/// Validate all fields, bounds, timestamps, and lineage invariants of `session`.
pub(crate) fn validate_session(session: &RuchySession) -> Result<(), SessionError> {
    validate_id("session_id", &session.session_id)?;
    if let Some(parent) = &session.parent_session_id {
        validate_id("parent_session_id", parent)?;
        if parent == &session.session_id {
            return Err(SessionError::InvalidField {
                field: "parent_session_id",
                reason: "parent_session_id must not equal session_id",
            });
        }
    }
    validate_version(&session.ruchy_version)?;

    let started = parse_utc_timestamp("started_at_utc", &session.started_at_utc)?;
    let finished = match &session.finished_at_utc {
        Some(fin) => {
            let parsed = parse_utc_timestamp("finished_at_utc", fin)?;
            if parsed < started {
                return Err(SessionError::NonMonotonicTimestamps {
                    earlier_field: "started_at_utc",
                    earlier: session.started_at_utc.clone(),
                    later_field: "finished_at_utc",
                    later: fin.clone(),
                });
            }
            Some(parsed)
        }
        None => None,
    };

    if session.tags.len() > MAX_TAGS {
        return Err(SessionError::LimitExceeded {
            field: "tags",
            actual: session.tags.len(),
            max: MAX_TAGS,
        });
    }
    for (idx, tag) in session.tags.iter().enumerate() {
        validate_tag(tag)?;
        if session.tags[..idx].iter().any(|prev| prev == tag) {
            return Err(SessionError::InvalidField {
                field: "tags",
                reason: "duplicate tag in session metadata",
            });
        }
    }

    if session.cells.len() > MAX_CELLS {
        return Err(SessionError::LimitExceeded {
            field: "cells",
            actual: session.cells.len(),
            max: MAX_CELLS,
        });
    }

    for (idx, cell) in session.cells.iter().enumerate() {
        validate_cell(idx, cell, started, finished, session)?;
    }

    Ok(())
}

fn validate_cell(
    idx: usize,
    cell: &Cell,
    started: crate::time::UtcTimestamp,
    finished: Option<crate::time::UtcTimestamp>,
    session: &RuchySession,
) -> Result<(), SessionError> {
    if cell.source.len() > MAX_SOURCE_BYTES {
        return Err(SessionError::LimitExceeded {
            field: "cell.source",
            actual: cell.source.len(),
            max: MAX_SOURCE_BYTES,
        });
    }
    if cell.outputs.len() > MAX_OUTPUTS_PER_CELL {
        return Err(SessionError::LimitExceeded {
            field: "cell.outputs",
            actual: cell.outputs.len(),
            max: MAX_OUTPUTS_PER_CELL,
        });
    }
    if cell.kind == CellKind::Markdown && !cell.outputs.is_empty() {
        return Err(SessionError::InvalidCell {
            index: idx,
            reason: "markdown cells must not carry execution outputs",
        });
    }
    if let Some(ts) = &cell.executed_at_utc {
        validate_cell_timestamp(ts, started, finished, session)?;
    }
    validate_cell_outputs(&cell.outputs)
}

fn validate_cell_timestamp(
    ts: &str,
    started: crate::time::UtcTimestamp,
    finished: Option<crate::time::UtcTimestamp>,
    session: &RuchySession,
) -> Result<(), SessionError> {
    let parsed = parse_utc_timestamp("cell.executed_at_utc", ts)?;
    if parsed < started {
        return Err(SessionError::NonMonotonicTimestamps {
            earlier_field: "started_at_utc",
            earlier: session.started_at_utc.clone(),
            later_field: "cell.executed_at_utc",
            later: ts.to_string(),
        });
    }
    if let (Some(fin), Some(fin_str)) = (finished, &session.finished_at_utc) {
        if parsed > fin {
            return Err(SessionError::NonMonotonicTimestamps {
                earlier_field: "cell.executed_at_utc",
                earlier: ts.to_string(),
                later_field: "finished_at_utc",
                later: fin_str.clone(),
            });
        }
    }
    Ok(())
}

fn validate_cell_outputs(outputs: &[CellOutput]) -> Result<(), SessionError> {
    for output in outputs {
        let text = match output {
            CellOutput::Value(s) | CellOutput::Stdout(s) | CellOutput::Error(s) => s,
        };
        if text.len() > MAX_OUTPUT_BYTES {
            return Err(SessionError::LimitExceeded {
                field: "cell.output",
                actual: text.len(),
                max: MAX_OUTPUT_BYTES,
            });
        }
    }
    Ok(())
}

fn validate_id(field: &'static str, value: &str) -> Result<(), SessionError> {
    if value.is_empty() {
        return Err(SessionError::InvalidField {
            field,
            reason: "must not be empty",
        });
    }
    if value.len() > MAX_ID_LEN {
        return Err(SessionError::LimitExceeded {
            field,
            actual: value.len(),
            max: MAX_ID_LEN,
        });
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(SessionError::InvalidField {
            field,
            reason: "contains disallowed characters (allowed: ASCII [A-Za-z0-9._:-])",
        });
    }
    Ok(())
}

fn validate_version(value: &str) -> Result<(), SessionError> {
    if value.is_empty() {
        return Err(SessionError::InvalidField {
            field: "ruchy_version",
            reason: "must not be empty",
        });
    }
    if value.len() > MAX_VERSION_LEN {
        return Err(SessionError::LimitExceeded {
            field: "ruchy_version",
            actual: value.len(),
            max: MAX_VERSION_LEN,
        });
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'))
    {
        return Err(SessionError::InvalidField {
            field: "ruchy_version",
            reason: "contains disallowed characters (allowed: ASCII [A-Za-z0-9._+-])",
        });
    }
    Ok(())
}

fn validate_tag(value: &str) -> Result<(), SessionError> {
    if value.is_empty() {
        return Err(SessionError::InvalidField {
            field: "tags",
            reason: "tag must not be empty",
        });
    }
    if value.len() > MAX_TAG_LEN {
        return Err(SessionError::LimitExceeded {
            field: "tags",
            actual: value.len(),
            max: MAX_TAG_LEN,
        });
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'))
    {
        return Err(SessionError::InvalidField {
            field: "tags",
            reason: "tag contains disallowed characters (allowed: ASCII [A-Za-z0-9._:/-])",
        });
    }
    Ok(())
}
