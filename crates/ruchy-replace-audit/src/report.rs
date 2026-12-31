//! RFC 8259 JSON and sanitized CommonMark report renderers for `ruchy-replace-audit`.

use crate::model::{AuditError, AuditVerdict, CrateAuditReport, MAX_REPORT_BYTES};
use std::fmt::Write;

/// Explicit expressibility disclaimer emitted in every Markdown report.
pub const MARKDOWN_DISCLAIMER: &str =
    "Profile first — expressibility report only; no speed is promised prior to measurement.";

fn is_escaped_unicode(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200E}'
                | '\u{200F}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
        )
}

/// Escape a string per RFC 8259, also escaping DEL, C1 controls, LS/PS, and Bidi controls.
pub fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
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
            c if is_escaped_unicode(c) => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Format an untrusted string as a safe CommonMark/GFM inline code cell.
pub fn sanitize_md_cell(s: &str) -> String {
    let mut clean = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => clean.push_str("\\\\"),
            '|' => clean.push_str("\\|"),
            c if is_escaped_unicode(c) => {
                let code = c as u32;
                if code <= 0xff {
                    let _ = write!(clean, "\\x{code:02x}");
                } else {
                    let _ = write!(clean, "\\u{{{code:04x}}}");
                }
            }
            c => clean.push(c),
        }
    }
    if clean.is_empty() {
        return String::from("(empty)");
    }
    let (mut max_run, mut cur_run) = (0usize, 0usize);
    for b in clean.bytes() {
        if b == b'`' {
            cur_run += 1;
            max_run = max_run.max(cur_run);
        } else {
            cur_run = 0;
        }
    }
    let fence = "`".repeat(max_run + 1);
    let all_spaces = clean.bytes().all(|b| b == b' ');
    let pad = clean.starts_with('`')
        || clean.ends_with('`')
        || (!all_spaces && clean.starts_with(' ') && clean.ends_with(' '));
    if pad {
        format!("{fence} {clean} {fence}")
    } else {
        format!("{fence}{clean}{fence}")
    }
}

fn push_checked(out: &mut String, piece: &str) -> Result<(), AuditError> {
    if out.len().saturating_add(piece.len()) > MAX_REPORT_BYTES {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    out.push_str(piece);
    Ok(())
}

/// Render a canonical RFC 8259 JSON expressibility report, enforcing `MAX_REPORT_BYTES`.
pub fn render_json_report(report: &CrateAuditReport) -> Result<String, AuditError> {
    let mut out = String::new();
    let header = format!(
        "{{\"crate_name\":{},\"expressible_count\":{},\"blocked_count\":{},\"functions\":[",
        escape_json_str(&report.crate_name),
        report.expressible_count,
        report.blocked_count
    );
    push_checked(&mut out, &header)?;

    for (i, func) in report.functions.iter().enumerate() {
        if i > 0 {
            push_checked(&mut out, ",")?;
        }
        let (verdict_tag, blockers_json) = match &func.verdict {
            AuditVerdict::ExpressibleNow => ("expressible_now", String::from("[]")),
            AuditVerdict::Blocked(list) => {
                let tags: Vec<String> = list.iter().map(|b| escape_json_str(b.tag())).collect();
                ("blocked", format!("[{}]", tags.join(",")))
            }
        };
        let row = format!(
            "{{\"name\":{},\"line\":{},\"byte_len\":{},\"verdict\":\"{}\",\"blockers\":{}}}",
            escape_json_str(&func.name),
            func.line,
            func.byte_len,
            verdict_tag,
            blockers_json
        );
        push_checked(&mut out, &row)?;
    }

    push_checked(&mut out, "]}")?;
    Ok(out)
}

/// Render a sanitized CommonMark expressibility table, enforcing `MAX_REPORT_BYTES`.
pub fn render_markdown_report(report: &CrateAuditReport) -> Result<String, AuditError> {
    let mut out = String::new();
    let intro = format!(
        "Crate: {} — {} expressible, {} blocked\n\n_{}_\n\n| Function | Line | Bytes | Verdict | Blockers |\n|---|---:|---:|---|---|\n",
        sanitize_md_cell(&report.crate_name),
        report.expressible_count,
        report.blocked_count,
        MARKDOWN_DISCLAIMER
    );
    push_checked(&mut out, &intro)?;

    for func in &report.functions {
        let (verdict, blockers) = match &func.verdict {
            AuditVerdict::ExpressibleNow => ("expressible_now", String::from("-")),
            AuditVerdict::Blocked(list) => {
                let tags: Vec<&str> = list.iter().map(|b| b.tag()).collect();
                ("blocked", tags.join(", "))
            }
        };
        let row = format!(
            "| {} | {} | {} | `{}` | {} |\n",
            sanitize_md_cell(&func.name),
            func.line,
            func.byte_len,
            verdict,
            blockers
        );
        push_checked(&mut out, &row)?;
    }

    Ok(out)
}
