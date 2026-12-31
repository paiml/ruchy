//! Deterministic offline single-file HTML5 + inline SVG and RFC 8259 JSON reporters.

use crate::schema::{
    is_stripped_control, ComparisonCase, Outcome, SelfCheckError, SelfCheckReport,
    BROWSER_NATIVE_DISCLAIMER,
};
use std::fmt::Write as _;

/// Maximum permitted output size in bytes for rendered HTML or JSON reports (4 MiB).
pub const MAX_REPORT_BYTES: usize = 4 * 1024 * 1024;

/// Render a deterministic, offline single-file HTML5 + inline SVG self-check report.
///
/// Escapes all dynamic text strictly, strips ASCII control characters, emits zero
/// `<script>` tags, and references zero external URLs or CDNs.
pub fn render_html_report(report: &SelfCheckReport) -> Result<String, SelfCheckError> {
    report.validate()?;
    let mut out = String::new();
    let (wins, ties, losses) = report.counts();
    let exact_count = report.cases.iter().filter(|c| c.bit_exact).count();

    write_html_head(&mut out);
    write_html_header(&mut out, report, wins, ties, losses, exact_count)?;
    write_svg_chart(&mut out, &report.cases)?;
    for case in &report.cases {
        write_case_card(&mut out, case)?;
    }
    out.push_str("</main>\n</body>\n</html>\n");
    check_report_len(&out)?;
    Ok(out)
}

/// Render a deterministic RFC 8259 JSON summary of `report`.
pub fn render_json_summary(report: &SelfCheckReport) -> Result<String, SelfCheckError> {
    report.validate()?;
    let mut out = String::new();
    let (wins, ties, losses) = report.counts();
    out.push_str("{\"provenance\":{\"host_arch\":");
    write_json_str(&mut out, &report.provenance.host_arch)?;
    out.push_str(",\"date_utc\":");
    write_json_str(&mut out, &report.provenance.date_utc)?;
    out.push_str(",\"compiler_version\":");
    write_json_str(&mut out, &report.provenance.compiler_version)?;
    out.push_str("},\"disclaimer\":");
    write_json_str(&mut out, BROWSER_NATIVE_DISCLAIMER)?;
    let _ = write!(
        out,
        ",\"summary\":{{\"total\":{},\"wins\":{wins},\"ties\":{ties},\"losses\":{losses}}},\"cases\":[",
        report.cases.len()
    );
    for (i, case) in report.cases.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_case_json(&mut out, case)?;
    }
    out.push_str("]}");
    check_report_len(&out)?;
    Ok(out)
}

fn check_report_len(out: &str) -> Result<(), SelfCheckError> {
    if out.len() > MAX_REPORT_BYTES {
        return Err(SelfCheckError::LimitExceeded {
            field: "report",
            actual: out.len(),
            max: MAX_REPORT_BYTES,
        });
    }
    Ok(())
}

fn write_html_head(out: &mut String) {
    out.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<title>Ruchy Self-Check Side-by-Side Comparison</title>\n<style>\n");
    out.push_str("body{font-family:system-ui,sans-serif;margin:0;padding:1.5rem;background:#f8fafc;color:#0f172a}\n");
    out.push_str("main{max-width:1280px;margin:0 auto}\n");
    out.push_str(".banner{background:#fef3c7;border:1px solid #d97706;padding:.75rem 1rem;border-radius:6px;margin:1rem 0}\n");
    out.push_str(".badges{display:flex;gap:.75rem;flex-wrap:wrap;margin:.75rem 0}\n");
    out.push_str(
        ".badge{padding:.25rem .6rem;border-radius:4px;font-weight:600;font-size:.9rem}\n",
    );
    out.push_str(".win{background:#dcfce7;color:#166534}.tie{background:#e2e8f0;color:#334155}.loss{background:#fee2e2;color:#991b1b}\n");
    out.push_str(".card{background:#fff;border:1px solid #cbd5e1;border-radius:8px;padding:1rem;margin:1rem 0}\n");
    out.push_str(".panes{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:.75rem}\n");
    out.push_str("pre{background:#0f172a;color:#e2e8f0;padding:.75rem;border-radius:6px;overflow-x:auto;font-size:.82rem}\n");
    out.push_str("table{border-collapse:collapse;width:100%;margin-top:.75rem;font-size:.9rem}\n");
    out.push_str("th,td{border:1px solid #cbd5e1;padding:.4rem .6rem;text-align:left}\n");
    out.push_str("svg{max-width:100%;height:auto;background:#fff;border:1px solid #cbd5e1;border-radius:8px}\n");
    out.push_str("</style>\n</head>\n<body>\n<main>\n");
}

fn write_html_header(
    out: &mut String,
    report: &SelfCheckReport,
    wins: usize,
    ties: usize,
    losses: usize,
    exact_count: usize,
) -> Result<(), SelfCheckError> {
    out.push_str("<h1>Ruchy Self-Check Side-by-Side Comparison</h1>\n<p><strong>Host:</strong> ");
    escape_html_bounded(out, &report.provenance.host_arch)?;
    out.push_str(" | <strong>Date (UTC):</strong> ");
    escape_html_bounded(out, &report.provenance.date_utc)?;
    out.push_str(" | <strong>Compiler:</strong> ");
    escape_html_bounded(out, &report.provenance.compiler_version)?;
    out.push_str("</p>\n<div class=\"badges\">");
    let _ = write!(
        out,
        "<span class=\"badge win\">Wins: {wins}</span>\
         <span class=\"badge tie\">Ties: {ties}</span>\
         <span class=\"badge loss\">Losses: {losses}</span>\
         <span class=\"badge tie\">Bit-Exact: {exact_count}/{}</span>",
        report.cases.len()
    );
    out.push_str("</div>\n<div class=\"banner\"><strong>Native vs Browser/WASM:</strong> ");
    escape_html_bounded(out, BROWSER_NATIVE_DISCLAIMER)?;
    out.push_str("</div>\n");
    check_report_len(out)
}

fn write_svg_chart(out: &mut String, cases: &[ComparisonCase]) -> Result<(), SelfCheckError> {
    let row_h = 28usize;
    let height = 40 + cases.len() * row_h;
    let _ = writeln!(
        out,
        "<svg viewBox=\"0 0 760 {height}\" role=\"img\" aria-label=\"Speedup ratio chart\">"
    );
    out.push_str("<line x1=\"360\" y1=\"10\" x2=\"360\" y2=\"");
    let _ = write!(out, "{}", height.saturating_sub(10));
    out.push_str("\" stroke=\"#64748b\" stroke-dasharray=\"4 2\"/>\n");
    for (idx, case) in cases.iter().enumerate() {
        let y = 20 + idx * row_h;
        let raw_ratio = case.explanation.speedup_ratio();
        let bar_w = (raw_ratio.clamp(0.0, 2.5) * 140.0).round() as usize;
        let fill = match case.outcome {
            Outcome::Win => "#16a34a",
            Outcome::Tie => "#64748b",
            Outcome::Loss => "#dc2626",
        };
        let _ = write!(
            out,
            "<text x=\"8\" y=\"{}\" font-size=\"12\" fill=\"#0f172a\">",
            y + 14
        );
        let label_id = truncate_svg_label(&case.id);
        escape_html_bounded(out, &label_id)?;
        let ratio_text = format_svg_ratio(raw_ratio);
        let _ = writeln!(
            out,
            "</text><rect x=\"220\" y=\"{y}\" width=\"{bar_w}\" height=\"18\" fill=\"{fill}\" rx=\"3\"/>\
             <text x=\"{}\" y=\"{}\" font-size=\"11\" fill=\"#0f172a\">{ratio_text} ({})</text>",
            226 + bar_w,
            y + 13,
            case.outcome.label()
        );
        check_report_len(out)?;
    }
    out.push_str("</svg>\n");
    check_report_len(out)
}

fn truncate_svg_label(id: &str) -> String {
    if id.len() <= 28 {
        id.to_string()
    } else {
        format!("{}...", &id[..25])
    }
}

fn format_svg_ratio(ratio: f64) -> String {
    if ratio >= 10_000.0 {
        ">9999x".to_string()
    } else {
        format!("{ratio:.2}x")
    }
}

fn write_case_card(out: &mut String, case: &ComparisonCase) -> Result<(), SelfCheckError> {
    out.push_str("<section class=\"card\" data-case-id=\"");
    escape_html_bounded(out, &case.id)?;
    out.push_str("\" data-set=\"");
    out.push_str(case.set.tag());
    out.push_str("\">\n<h2>");
    escape_html_bounded(out, &case.title)?;
    out.push_str(" <span class=\"badge ");
    out.push_str(case.outcome.tag());
    out.push_str("\">");
    out.push_str(case.outcome.label());
    out.push_str("</span></h2>\n<div class=\"panes\">\n");
    write_code_pane(out, "Plain Rust", &case.plain_rust)?;
    write_code_pane(out, "Ruchy Source", &case.ruchy_source)?;
    write_code_pane(out, "Ruchy-Emitted Rust", &case.ruchy_emitted_rust)?;
    out.push_str("</div>\n");
    write_case_tables(out, case)?;
    out.push_str("</section>\n");
    check_report_len(out)
}

fn write_code_pane(out: &mut String, heading: &str, code: &str) -> Result<(), SelfCheckError> {
    let _ = write!(out, "<div><h3>{heading}</h3><pre><code>");
    escape_html_bounded(out, code)?;
    out.push_str("</code></pre></div>\n");
    check_report_len(out)
}

fn write_case_tables(out: &mut String, case: &ComparisonCase) -> Result<(), SelfCheckError> {
    out.push_str("<table><tr><th>Native (ns)</th><th>Browser/WASM (ns, separate)</th><th>Bit-Exact</th><th>Instructions (Plain / Ruchy)</th><th>Vectorized</th></tr><tr>");
    let wasm = match case.timing.wasm_ns {
        Some(ns) => ns.to_string(),
        None => "n/a".to_string(),
    };
    let _ = writeln!(
        out,
        "<td>{}</td><td>{wasm}</td><td>{}</td><td>{} / {} ({:.2}x)</td><td>{}</td></tr></table>",
        case.timing.native_ns,
        case.bit_exact,
        case.explanation.instruction_count_plain,
        case.explanation.instruction_count_ruchy,
        case.explanation.speedup_ratio(),
        case.explanation.vectorized
    );
    out.push_str(
        "<table><tr><th>Omitted-Checks Proof</th><th>Rejected Candidates</th></tr><tr><td>",
    );
    match &case.explanation.omitted_checks_proof {
        Some(proof) => escape_html_bounded(out, proof)?,
        None => out.push_str("none"),
    }
    out.push_str("</td><td>");
    if case.explanation.rejected_candidates.is_empty() {
        out.push_str("none");
    } else {
        for (i, cand) in case.explanation.rejected_candidates.iter().enumerate() {
            if i > 0 {
                out.push_str("; ");
            }
            escape_html_bounded(out, cand)?;
        }
    }
    out.push_str("</td></tr></table>\n");
    check_report_len(out)
}

fn write_case_json(out: &mut String, case: &ComparisonCase) -> Result<(), SelfCheckError> {
    out.push_str("{\"id\":");
    write_json_str(out, &case.id)?;
    out.push_str(",\"set\":");
    write_json_str(out, case.set.tag())?;
    out.push_str(",\"title\":");
    write_json_str(out, &case.title)?;
    let _ = write!(
        out,
        ",\"bit_exact\":{},\"outcome\":\"{}\",\"timing\":{{\"native_ns\":{},\"wasm_ns\":",
        case.bit_exact,
        case.outcome.tag(),
        case.timing.native_ns
    );
    match case.timing.wasm_ns {
        Some(ns) => {
            let _ = write!(out, "{ns}");
        }
        None => out.push_str("null"),
    }
    let _ = write!(
        out,
        "}},\"explanation\":{{\"instruction_count_plain\":{},\"instruction_count_ruchy\":{},\"vectorized\":{},\"omitted_checks_proof\":",
        case.explanation.instruction_count_plain,
        case.explanation.instruction_count_ruchy,
        case.explanation.vectorized
    );
    match &case.explanation.omitted_checks_proof {
        Some(proof) => write_json_str(out, proof)?,
        None => out.push_str("null"),
    }
    out.push_str(",\"rejected_candidates\":[");
    for (i, cand) in case.explanation.rejected_candidates.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_json_str(out, cand)?;
    }
    out.push_str("]}}");
    check_report_len(out)
}

/// Escape HTML special characters (`&`, `<`, `>`, `"`, `'`) and strip C0/DEL/C1
/// and Unicode bidirectional control characters.
pub fn escape_html(out: &mut String, s: &str) {
    for ch in s.chars() {
        push_escaped_html_char(out, ch);
    }
}

fn escape_html_bounded(out: &mut String, s: &str) -> Result<(), SelfCheckError> {
    for ch in s.chars() {
        push_escaped_html_char(out, ch);
        check_report_len(out)?;
    }
    Ok(())
}

fn push_escaped_html_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        '\n' | '\t' => out.push(ch),
        c if is_stripped_control(c) => {}
        c => out.push(c),
    }
}

fn write_json_str(out: &mut String, s: &str) -> Result<(), SelfCheckError> {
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
            c if (c as u32) < 0x20 || is_stripped_control(c) => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
        check_report_len(out)?;
    }
    out.push('"');
    check_report_len(out)
}
