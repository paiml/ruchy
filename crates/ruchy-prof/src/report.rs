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
            let safe_name = f.name.replace('|', "\\|");
            let _ = writeln!(
                out,
                "| {} | `{}` | {} | {} | {} | {:.2}% | {} |",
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
            "Baseline: {} ticks | Candidate: {} ticks | Speedup: {:.3}x\n",
            self.baseline_total_ticks, self.candidate_total_ticks, self.speedup
        );
        out.push_str("| Idx | Function | Baseline | Candidate | Delta | Speedup | Status |\n");
        out.push_str("|---:|---|---:|---:|---:|---:|---|\n");
        for e in &self.entries {
            let safe_name = e.name.replace('|', "\\|");
            let _ = writeln!(
                out,
                "| {} | `{}` | {} | {} | {:+} | {:.3}x | {} |",
                e.func_idx,
                safe_name,
                e.baseline_exclusive,
                e.candidate_exclusive,
                e.delta_ticks,
                e.speedup,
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
