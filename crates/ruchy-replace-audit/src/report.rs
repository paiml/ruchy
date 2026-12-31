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

fn push_checked(out: &mut String, piece: &str) -> Result<(), AuditError> {
    if out.len().saturating_add(piece.len()) > MAX_REPORT_BYTES {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    out.push_str(piece);
    Ok(())
}

fn push_char_checked(out: &mut String, ch: char) -> Result<(), AuditError> {
    if out.len().saturating_add(ch.len_utf8()) > MAX_REPORT_BYTES {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    out.push(ch);
    Ok(())
}

fn push_json_escaped(out: &mut String, s: &str) -> Result<(), AuditError> {
    if out.len().saturating_add(s.len()).saturating_add(2) > MAX_REPORT_BYTES {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    push_char_checked(out, '"')?;
    for ch in s.chars() {
        match ch {
            '"' => push_checked(out, "\\\"")?,
            '\\' => push_checked(out, "\\\\")?,
            '\u{08}' => push_checked(out, "\\b")?,
            '\u{0C}' => push_checked(out, "\\f")?,
            '\n' => push_checked(out, "\\n")?,
            '\r' => push_checked(out, "\\r")?,
            '\t' => push_checked(out, "\\t")?,
            c if is_escaped_unicode(c) => {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                let code = c as u32;
                let buf = [
                    b'\\',
                    b'u',
                    HEX[((code >> 12) & 0xf) as usize],
                    HEX[((code >> 8) & 0xf) as usize],
                    HEX[((code >> 4) & 0xf) as usize],
                    HEX[(code & 0xf) as usize],
                ];
                let esc = std::str::from_utf8(&buf).unwrap_or("\\u0000");
                push_checked(out, esc)?;
            }
            c => push_char_checked(out, c)?,
        }
    }
    push_char_checked(out, '"')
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

fn sanitize_md_inner_bounded(s: &str, budget: usize) -> Result<String, AuditError> {
    if s.len() > budget {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    let mut clean = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => append_bounded(&mut clean, "\\\\", budget)?,
            '|' => append_bounded(&mut clean, "\\|", budget)?,
            c if is_escaped_unicode(c) => {
                let code = c as u32;
                let esc = if code <= 0xff {
                    format!("\\x{code:02x}")
                } else {
                    format!("\\u{{{code:04x}}}")
                };
                append_bounded(&mut clean, &esc, budget)?;
            }
            c => {
                if clean.len().saturating_add(c.len_utf8()) > budget {
                    return Err(AuditError::ReportTooLarge {
                        max: MAX_REPORT_BYTES,
                    });
                }
                clean.push(c);
            }
        }
    }
    Ok(clean)
}

fn append_bounded(dst: &mut String, piece: &str, budget: usize) -> Result<(), AuditError> {
    if dst.len().saturating_add(piece.len()) > budget {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    dst.push_str(piece);
    Ok(())
}

fn max_backtick_run(s: &str) -> usize {
    let (mut max_run, mut cur_run) = (0usize, 0usize);
    for b in s.bytes() {
        if b == b'`' {
            cur_run += 1;
            max_run = max_run.max(cur_run);
        } else {
            cur_run = 0;
        }
    }
    max_run
}

fn needs_code_padding(clean: &str) -> bool {
    let all_spaces = clean.bytes().all(|b| b == b' ');
    clean.starts_with('`')
        || clean.ends_with('`')
        || (!all_spaces && clean.starts_with(' ') && clean.ends_with(' '))
}

fn push_md_cell(out: &mut String, s: &str) -> Result<(), AuditError> {
    let budget = MAX_REPORT_BYTES.saturating_sub(out.len());
    let clean = sanitize_md_inner_bounded(s, budget)?;
    if clean.is_empty() {
        return push_checked(out, "(empty)");
    }
    let fence_len = max_backtick_run(&clean) + 1;
    let pad = needs_code_padding(&clean);
    let total = fence_len
        .saturating_mul(2)
        .saturating_add(clean.len())
        .saturating_add(if pad { 2 } else { 0 });
    if out.len().saturating_add(total) > MAX_REPORT_BYTES {
        return Err(AuditError::ReportTooLarge {
            max: MAX_REPORT_BYTES,
        });
    }
    for _ in 0..fence_len {
        out.push('`');
    }
    if pad {
        out.push(' ');
    }
    out.push_str(&clean);
    if pad {
        out.push(' ');
    }
    for _ in 0..fence_len {
        out.push('`');
    }
    Ok(())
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
    let fence = "`".repeat(max_backtick_run(&clean) + 1);
    if needs_code_padding(&clean) {
        format!("{fence} {clean} {fence}")
    } else {
        format!("{fence}{clean}{fence}")
    }
}

/// Render a canonical RFC 8259 JSON expressibility report, validating invariants
/// and enforcing `MAX_REPORT_BYTES` incrementally.
pub fn render_json_report(report: &CrateAuditReport) -> Result<String, AuditError> {
    report.validate()?;
    let mut out = String::new();
    push_checked(&mut out, "{\"crate_name\":")?;
    push_json_escaped(&mut out, &report.crate_name)?;
    push_checked(
        &mut out,
        &format!(
            ",\"expressible_count\":{},\"blocked_count\":{},\"functions\":[",
            report.expressible_count, report.blocked_count
        ),
    )?;

    for (i, func) in report.functions.iter().enumerate() {
        if i > 0 {
            push_checked(&mut out, ",")?;
        }
        push_checked(&mut out, "{\"name\":")?;
        push_json_escaped(&mut out, &func.name)?;
        let (verdict_tag, blockers) = match &func.verdict {
            AuditVerdict::ExpressibleNow => ("expressible_now", &[][..]),
            AuditVerdict::Blocked(list) => ("blocked", list.as_slice()),
        };
        push_checked(
            &mut out,
            &format!(
                ",\"line\":{},\"byte_len\":{},\"verdict\":\"{}\",\"blockers\":[",
                func.line, func.byte_len, verdict_tag
            ),
        )?;
        for (j, blocker) in blockers.iter().enumerate() {
            if j > 0 {
                push_checked(&mut out, ",")?;
            }
            push_json_escaped(&mut out, blocker.tag())?;
        }
        push_checked(&mut out, "]}")?;
    }

    push_checked(&mut out, "]}")?;
    Ok(out)
}

/// Render a sanitized CommonMark expressibility table, validating invariants
/// and enforcing `MAX_REPORT_BYTES` incrementally.
pub fn render_markdown_report(report: &CrateAuditReport) -> Result<String, AuditError> {
    report.validate()?;
    let mut out = String::new();
    push_checked(&mut out, "Crate: ")?;
    push_md_cell(&mut out, &report.crate_name)?;
    push_checked(
        &mut out,
        &format!(
            " — {} expressible, {} blocked\n\n_{}_\n\n| Function | Line | Bytes | Verdict | Blockers |\n|---|---:|---:|---|---|\n",
            report.expressible_count, report.blocked_count, MARKDOWN_DISCLAIMER
        ),
    )?;

    for func in &report.functions {
        push_checked(&mut out, "| ")?;
        push_md_cell(&mut out, &func.name)?;
        let (verdict, blockers) = match &func.verdict {
            AuditVerdict::ExpressibleNow => ("expressible_now", String::from("-")),
            AuditVerdict::Blocked(list) => {
                let tags: Vec<&str> = list.iter().map(|b| b.tag()).collect();
                ("blocked", tags.join(", "))
            }
        };
        push_checked(
            &mut out,
            &format!(
                " | {} | {} | `{}` | {} |\n",
                func.line, func.byte_len, verdict, blockers
            ),
        )?;
    }

    Ok(out)
}
