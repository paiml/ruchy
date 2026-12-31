//! Agent-readable canonical JSON (RFC 8259) and Markdown emitters.

use crate::profile::{DiffStatus, ProfileDiff, ProfileSummary};
use std::fmt::Write;

/// Escape a string according to RFC 8259 JSON string rules.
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
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn fmt_json_f64(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.4}")
    } else {
        "null".to_string()
    }
}

fn fmt_md_speedup(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.3}x")
    } else {
        "n/a".to_string()
    }
}

/// Format an untrusted identifier as a safe CommonMark/GFM inline code span inside a table cell.
/// Replaces control characters (C0, DEL, C1) and Unicode Bidi overrides with `\u{...}` / `\xNN`,
/// escapes `\` before `|`, and wraps in a CommonMark backtick fence strictly longer than any
/// contiguous backtick run inside.
pub fn sanitize_md_code_cell(s: &str) -> String {
    let mut clean = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => clean.push_str("\\\\"),
            '|' => clean.push_str("\\|"),
            c if c.is_control()
                || matches!(
                    c,
                    '\u{061C}'
                        | '\u{200E}'
                        | '\u{200F}'
                        | '\u{2028}'
                        | '\u{2029}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                ) =>
            {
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
        || (!all_spaces && (clean.starts_with(' ') && clean.ends_with(' ')));
    if pad {
        format!("{fence} {clean} {fence}")
    } else {
        format!("{fence}{clean}{fence}")
    }
}

impl ProfileSummary {
    /// Emit canonical, deterministic RFC 8259 JSON for coding-agent consumption.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "{{\"total_ticks\":{},\"total_events\":{},\"functions\":[",
            self.total_ticks, self.total_events
        );
        for (i, f) in self.functions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(
                out,
                "{{\"func_idx\":{},\"name\":{},\"calls\":{},\"inclusive_ticks\":{},\"exclusive_ticks\":{},\"pct_exclusive\":{},\"body_bytes\":{},\"imported\":{}}}",
                f.func_idx,
                escape_json_str(&f.name),
                f.calls,
                f.inclusive_ticks,
                f.exclusive_ticks,
                fmt_json_f64(f.pct_exclusive),
                f.body_bytes,
                f.imported
            );
        }
        out.push_str("]}");
        out
    }

    /// Emit a clean Markdown table ranked by exclusive ticks descending.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Total ticks: {} ({} events)\n",
            self.total_ticks, self.total_events
        );
        out.push_str("| Idx | Function | Calls | Exclusive | Inclusive | Share | Bytes |\n");
        out.push_str("|---:|---|---:|---:|---:|---:|---:|\n");
        for f in &self.functions {
            let safe_name = sanitize_md_code_cell(&f.name);
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {:.2}% | {} |",
                f.func_idx,
                safe_name,
                f.calls,
                f.exclusive_ticks,
                f.inclusive_ticks,
                f.pct_exclusive,
                f.body_bytes
            );
        }
        out
    }
}

impl ProfileDiff {
    /// Emit canonical, deterministic RFC 8259 JSON for baseline-vs-candidate diff.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "{{\"baseline_total_ticks\":{},\"candidate_total_ticks\":{},\"speedup\":{},\"entries\":[",
            self.baseline_total_ticks,
            self.candidate_total_ticks,
            fmt_json_f64(self.speedup)
        );
        for (i, e) in self.entries.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let status = status_str(e.status);
            let _ = write!(
                out,
                "{{\"func_idx\":{},\"name\":{},\"baseline_exclusive\":{},\"candidate_exclusive\":{},\"delta_ticks\":{},\"speedup\":{},\"status\":\"{}\"}}",
                e.func_idx,
                escape_json_str(&e.name),
                e.baseline_exclusive,
                e.candidate_exclusive,
                e.delta_ticks,
                fmt_json_f64(e.speedup),
                status
            );
        }
        out.push_str("]}");
        out
    }

    /// Emit a clean Markdown table comparing baseline vs candidate runs.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Baseline: {} ticks | Candidate: {} ticks | Speedup: {}\n",
            self.baseline_total_ticks,
            self.candidate_total_ticks,
            fmt_md_speedup(self.speedup)
        );
        out.push_str("| Idx | Function | Baseline | Candidate | Delta | Speedup | Status |\n");
        out.push_str("|---:|---|---:|---:|---:|---:|---|\n");
        for e in &self.entries {
            let safe_name = sanitize_md_code_cell(&e.name);
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {:+} | {} | {} |",
                e.func_idx,
                safe_name,
                e.baseline_exclusive,
                e.candidate_exclusive,
                e.delta_ticks,
                fmt_md_speedup(e.speedup),
                status_str(e.status)
            );
        }
        out
    }
}

fn status_str(s: DiffStatus) -> &'static str {
    match s {
        DiffStatus::Improved => "improved",
        DiffStatus::Regressed => "regressed",
        DiffStatus::Unchanged => "unchanged",
    }
}
