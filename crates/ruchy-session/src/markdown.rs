//! Deterministic literate Markdown export with fence-length escaping.

use crate::{CellKind, CellOutput, RuchySession};
use std::fmt::Write as _;

/// Compute a backtick fence strictly longer than any contiguous backtick run
/// inside `body`, with a minimum length of 3.
#[must_use]
pub(crate) fn safe_fence(body: &str) -> String {
    let mut max_run = 0usize;
    let mut current = 0usize;
    for b in body.bytes() {
        if b == b'`' {
            current += 1;
            if current > max_run {
                max_run = current;
            }
        } else {
            current = 0;
        }
    }
    let width = if max_run >= 3 { max_run + 1 } else { 3 };
    "`".repeat(width)
}

/// Validate that a [`CellKind::Markdown`] cell cannot break out of or swallow
/// subsequent cells in the rendered CommonMark document.
#[must_use]
pub(crate) fn check_markdown_prose(source: &str) -> Option<&'static str> {
    if source.contains('\r') {
        return Some("markdown cell must not contain carriage return (\\r)");
    }
    if source.contains("```") || source.contains("~~~") {
        return Some(
            "markdown cell must not contain fenced code delimiters (``` or ~~~); use CellKind::Code",
        );
    }
    if contains_html_tag_start(source) {
        return Some("markdown cell must not contain raw HTML tags or comments");
    }
    None
}

fn contains_html_tag_start(s: &str) -> bool {
    s.as_bytes()
        .windows(2)
        .any(|w| w[0] == b'<' && (w[1].is_ascii_alphabetic() || matches!(w[1], b'!' | b'?' | b'/')))
}

fn push_fenced(out: &mut String, lang: &str, body: &str) {
    let fence = safe_fence(body);
    let _ = writeln!(out, "{fence}{lang}");
    out.push_str(body);
    if !body.is_empty() && !body.ends_with('\n') {
        out.push('\n');
    }
    let _ = writeln!(out, "{fence}");
}

/// Render a validated [`RuchySession`] as deterministic literate Markdown.
#[must_use]
pub(crate) fn render_literate_markdown(session: &RuchySession, integrity_sha256: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Ruchy Session `{}`", session.session_id);
    out.push('\n');
    let _ = writeln!(out, "- **Ruchy Version:** `{}`", session.ruchy_version);
    let _ = writeln!(out, "- **Started (UTC):** `{}`", session.started_at_utc);
    if let Some(finished) = &session.finished_at_utc {
        let _ = writeln!(out, "- **Finished (UTC):** `{finished}`");
    }
    if let Some(parent) = &session.parent_session_id {
        let _ = writeln!(out, "- **Parent Session:** `{parent}`");
    }
    if !session.tags.is_empty() {
        out.push_str("- **Tags:** ");
        for (i, tag) in session.tags.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            let _ = write!(out, "`{tag}`");
        }
        out.push('\n');
    }
    let _ = writeln!(out, "- **Integrity SHA-256:** `{integrity_sha256}`");
    out.push_str("\n---\n");

    for (idx, cell) in session.cells.iter().enumerate() {
        render_cell(&mut out, idx, cell);
    }

    out
}

fn render_cell(out: &mut String, idx: usize, cell: &crate::Cell) {
    out.push('\n');
    match cell.kind {
        CellKind::Markdown => {
            out.push_str(&cell.source);
            if !cell.source.is_empty() && !cell.source.ends_with('\n') {
                out.push('\n');
            }
        }
        CellKind::Code => {
            let cell_num = idx + 1;
            match &cell.executed_at_utc {
                Some(ts) => {
                    let _ = writeln!(out, "## Cell {cell_num} (`{ts}`)");
                }
                None => {
                    let _ = writeln!(out, "## Cell {cell_num}");
                }
            }
            out.push('\n');
            push_fenced(out, "ruchy", &cell.source);
            for output in &cell.outputs {
                render_output(out, output);
            }
        }
    }
}

fn render_output(out: &mut String, output: &CellOutput) {
    out.push('\n');
    let (label, text) = match output {
        CellOutput::Value(s) => ("Value", s.as_str()),
        CellOutput::Stdout(s) => ("Stdout", s.as_str()),
        CellOutput::Error(s) => ("Error", s.as_str()),
    };
    let _ = writeln!(out, "**{label}:**");
    out.push('\n');
    push_fenced(out, "text", text);
}

#[cfg(test)]
mod tests {
    use super::safe_fence;

    #[test]
    fn fence_scales_beyond_longest_backtick_run() {
        assert_eq!(safe_fence("let x = 1"), "```");
        assert_eq!(safe_fence("let s = \"``\""), "```");
        assert_eq!(safe_fence("let s = \"```\""), "````");
        assert_eq!(safe_fence("````ruchy\n``````"), "```````");
    }
}
