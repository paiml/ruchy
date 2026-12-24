//! Brick-tier (`<= 64 KiB` gz) `aprender-present-core` WASM dashboard for `https://paiml.github.io/ruchy/`.
//!
//! Renders 6 interactive panels; every figure is from a receipt in the repository
//! via `RecordingCanvas` + `DirtySubtreeTracker` -> `Vec<DrawCommand>` JSON + XML-escaped SVG.

mod outputs;
mod writes;

use presentar_core::dirty_layout::DirtySubtreeTracker;
use presentar_core::draw::DrawCommand;
use presentar_core::{Canvas, Color, Point, RecordingCanvas, Rect, TextStyle};
use std::cell::RefCell;
use std::fmt::Write as _;

#[derive(Clone, Debug, Default)]
pub struct KernelRow {
    pub id: String,
    pub proved: String,
    pub ruchy_ms: f64,
    pub naive_ms: f64,
    pub idiomatic_ms: f64,
    pub vs_naive: f64,
    pub vs_idiomatic: f64,
}

#[derive(Clone, Debug, Default)]
pub struct JitRow {
    pub file: String,
    pub vm_ms: f64,
    pub jit_ms: f64,
    pub rust_ms: f64,
    pub jit_speedup: f64,
}

#[derive(Clone, Debug)]
pub struct DashboardData {
    pub build_commit: String,
    // Panel 0: cross-arch-self-play-receipt.json
    pub sp_date: String,
    pub sp_rounds: u32,
    pub sp_bundles: u32,
    pub sp_files: u32,
    pub sp_promoted: bool,
    pub sp_loss_before: f64,
    pub sp_loss_after: f64,
    pub sp_apr_sha: String,
    pub sp_triples_sha: String,
    pub sp_hosts_bit_exact: bool,
    // Panel 1: self-play-scorecard.json
    pub sc_n_tasks: u32,
    pub sc_k_hidden: u32,
    pub sc_ctrl_p1: u32,
    pub sc_trn_p1: u32,
    pub sc_ctrl_p5: u32,
    pub sc_trn_p5: u32,
    pub sc_b: u32,
    pub sc_c: u32,
    pub sc_commit_sha: String,
    pub sc_m1_sha: String,
    // Panel 2: vs-rust-speedup.json (x86_64 & aarch64)
    pub kernels_x64: Vec<KernelRow>,
    pub kernels_arm: Vec<KernelRow>,
    // Panel 3: bench-receipt-{x86_64,arm64}.json
    pub jit_x64: Vec<JitRow>,
    pub jit_arm: Vec<JitRow>,
    // Panel 4: bench/r4/results
    pub outputs: outputs::Outputs,
}

impl Default for DashboardData {
    fn default() -> Self {
        Self {
            build_commit: "unloaded".into(),
            sp_date: "-".into(),
            sp_rounds: 0,
            sp_bundles: 0,
            sp_files: 0,
            sp_promoted: false,
            sp_loss_before: 0.0,
            sp_loss_after: 0.0,
            sp_apr_sha: "-".into(),
            sp_triples_sha: "-".into(),
            sp_hosts_bit_exact: false,
            sc_n_tasks: 0,
            sc_k_hidden: 0,
            sc_ctrl_p1: 0,
            sc_trn_p1: 0,
            sc_ctrl_p5: 0,
            sc_trn_p5: 0,
            sc_b: 0,
            sc_c: 0,
            sc_commit_sha: "-".into(),
            sc_m1_sha: "-".into(),
            kernels_x64: Vec::new(),
            kernels_arm: Vec::new(),
            jit_x64: Vec::new(),
            jit_arm: Vec::new(),
            outputs: outputs::Outputs::default(),
        }
    }
}

/// Exact O(n) log-space one-sided binomial tail: `sum_{j=b..n} C(n, j) * 2^{-n}`.
#[must_use]
pub fn exact_mcnemar_one_sided_p(b: u32, c: u32) -> f64 {
    let n = b.saturating_add(c);
    if n == 0 || b == 0 {
        return 1.0;
    }
    let nf = f64::from(n);
    let mut logc = 0.0_f64;
    for k in 1..=b {
        logc += (nf - f64::from(k) + 1.0).ln() - f64::from(k).ln();
    }
    let n_ln2 = nf * std::f64::consts::LN_2;
    let mut sum = (logc - n_ln2).exp();
    for j in b..n {
        logc += (nf - f64::from(j)).ln() - f64::from(j + 1).ln();
        sum += (logc - n_ln2).exp();
    }
    sum.min(1.0)
}

/// Honest FALSIFY-RUCHY-01 verdict (`PASS` iff `n >= 300`, `delta >= +5.0pp`, and `p < 0.01`).
#[must_use]
pub fn mcnemar_verdict(n_tasks: u32, b: u32, c: u32) -> (&'static str, f64, f64) {
    if n_tasks < 300 {
        return ("INVALID_N", 0.0, 1.0);
    }
    let delta_pp = 100.0 * (f64::from(b) - f64::from(c)) / f64::from(n_tasks);
    let p = exact_mcnemar_one_sided_p(b, c);
    if delta_pp >= 5.0 && p < 0.01 {
        ("PASS", delta_pp, p)
    } else {
        ("PIVOT_REQUIRED", delta_pp, p)
    }
}

/// Parse line-oriented manifest (`KEY=VALUE`, `K64|...`, `KARM|...`, `J64|...`, `JARM|...`)
/// produced from real `docs/benchmarks/*.json` receipts, and `R4|...` and `R4N|...` from
/// `bench/r4/results`.
#[must_use]
pub fn parse_manifest(text: &str) -> DashboardData {
    let mut d = DashboardData::default();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("K64|") {
            if let Some(r) = parse_kernel_row(rest) {
                d.kernels_x64.push(r);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("KARM|") {
            if let Some(r) = parse_kernel_row(rest) {
                d.kernels_arm.push(r);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("J64|") {
            if let Some(r) = parse_jit_row(rest) {
                d.jit_x64.push(r);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("JARM|") {
            if let Some(r) = parse_jit_row(rest) {
                d.jit_arm.push(r);
            }
            continue;
        }
        if line.starts_with("R4") {
            d.outputs.take(line);
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k {
            "build_commit" => d.build_commit = v.to_string(),
            "sp_date" => d.sp_date = v.to_string(),
            "sp_rounds" => d.sp_rounds = v.parse().unwrap_or(0),
            "sp_bundles" => d.sp_bundles = v.parse().unwrap_or(0),
            "sp_files" => d.sp_files = v.parse().unwrap_or(0),
            "sp_promoted" => d.sp_promoted = v == "true",
            "sp_loss_before" => d.sp_loss_before = v.parse().unwrap_or(0.0),
            "sp_loss_after" => d.sp_loss_after = v.parse().unwrap_or(0.0),
            "sp_apr_sha" => d.sp_apr_sha = v.to_string(),
            "sp_triples_sha" => d.sp_triples_sha = v.to_string(),
            "sp_hosts_bit_exact" => d.sp_hosts_bit_exact = v == "true",
            "sc_n_tasks" => d.sc_n_tasks = v.parse().unwrap_or(0),
            "sc_k_hidden" => d.sc_k_hidden = v.parse().unwrap_or(0),
            "sc_ctrl_p1" => d.sc_ctrl_p1 = v.parse().unwrap_or(0),
            "sc_trn_p1" => d.sc_trn_p1 = v.parse().unwrap_or(0),
            "sc_ctrl_p5" => d.sc_ctrl_p5 = v.parse().unwrap_or(0),
            "sc_trn_p5" => d.sc_trn_p5 = v.parse().unwrap_or(0),
            "sc_b" => d.sc_b = v.parse().unwrap_or(0),
            "sc_c" => d.sc_c = v.parse().unwrap_or(0),
            "sc_commit_sha" => d.sc_commit_sha = v.to_string(),
            "sc_m1_sha" => d.sc_m1_sha = v.to_string(),
            _ => {}
        }
    }
    d
}

fn parse_kernel_row(s: &str) -> Option<KernelRow> {
    let p: Vec<&str> = s.split('|').collect();
    if p.len() < 7 {
        return None;
    }
    Some(KernelRow {
        id: p[0].to_string(),
        proved: p[1].to_string(),
        ruchy_ms: p[2].parse().ok()?,
        naive_ms: p[3].parse().ok()?,
        idiomatic_ms: p[4].parse().ok()?,
        vs_naive: p[5].parse().ok()?,
        vs_idiomatic: p[6].parse().ok()?,
    })
}

fn parse_jit_row(s: &str) -> Option<JitRow> {
    let p: Vec<&str> = s.split('|').collect();
    if p.len() < 5 {
        return None;
    }
    Some(JitRow {
        file: p[0].to_string(),
        vm_ms: p[1].parse().ok()?,
        jit_ms: p[2].parse().ok()?,
        rust_ms: p[3].parse().ok()?,
        jit_speedup: p[4].parse().ok()?,
    })
}

fn short_sha(s: &str) -> &str {
    s.get(..12).unwrap_or(s)
}

fn ts(size: f32, color: Color) -> TextStyle {
    TextStyle {
        size,
        color,
        ..TextStyle::default()
    }
}

/// The width of the longest of these texts, and a little more: a character of the
/// fonts of the page is 0.6 em wide.
fn room(texts: &[String], size: f32) -> f32 {
    let longest = texts.iter().map(|t| t.chars().count()).max().unwrap_or(0);
    longest as f32 * size * 0.62
}

const BG: Color = Color {
    r: 0.055,
    g: 0.071,
    b: 0.102,
    a: 1.0,
};
const CARD: Color = Color {
    r: 0.098,
    g: 0.125,
    b: 0.176,
    a: 1.0,
};
const BORDER: Color = Color {
    r: 0.20,
    g: 0.26,
    b: 0.36,
    a: 1.0,
};
const TEXT: Color = Color {
    r: 0.92,
    g: 0.95,
    b: 0.99,
    a: 1.0,
};
const MUTED: Color = Color {
    r: 0.60,
    g: 0.68,
    b: 0.78,
    a: 1.0,
};
const ACCENT: Color = Color {
    r: 0.22,
    g: 0.74,
    b: 0.97,
    a: 1.0,
};
const GREEN: Color = Color {
    r: 0.13,
    g: 0.77,
    b: 0.37,
    a: 1.0,
};
const AMBER: Color = Color {
    r: 0.96,
    g: 0.62,
    b: 0.04,
    a: 1.0,
};
const PURPLE: Color = Color {
    r: 0.66,
    g: 0.33,
    b: 0.97,
    a: 1.0,
};

/// Render one of the dashboard panels via `aprender-present-core` `RecordingCanvas`.
#[must_use]
pub fn build_panel_commands(
    data: &DashboardData,
    panel_id: u32,
    width: f32,
    height: f32,
    arch_idx: u32,
    hover_x: f32,
    hover_y: f32,
) -> Vec<DrawCommand> {
    let mut tracker = DirtySubtreeTracker::new(6);
    tracker.mark_dirty((panel_id as usize).min(5));
    let _dirty = tracker.is_dirty((panel_id as usize).min(5));

    let mut c = RecordingCanvas::new();
    let w = width.max(320.0);
    let h = height.max(240.0);
    c.fill_rect(Rect::new(0.0, 0.0, w, h), BG);

    match panel_id {
        0 => draw_panel_self_play(&mut c, data, w, h),
        1 => draw_panel_scorecard(&mut c, data, w, h),
        2 => draw_panel_speedup(&mut c, data, w, h, arch_idx, hover_x, hover_y),
        3 => draw_panel_determinism(&mut c, data, w, h, arch_idx),
        4 => outputs::draw_best_rust(&mut c, &data.outputs, w, arch_idx),
        _ => writes::draw(&mut c, w),
    }

    let foot = format!(
        "aprender-present-core 0.82.0 | build commit {}",
        short_sha(&data.build_commit)
    );
    c.draw_text(&foot, Point::new(20.0, h - 14.0), &ts(11.0, MUTED));
    tracker.clear_all();
    c.take_commands()
}

fn draw_panel_self_play(c: &mut RecordingCanvas, d: &DashboardData, w: f32, _h: f32) {
    c.draw_text(
        "Panel 1: Two-Binary Teacher / Student Self-Play Loop (Cross-Arch Receipt)",
        Point::new(20.0, 30.0),
        &ts(16.0, TEXT),
    );
    let stages = [
        ("Teacher Binary", "--serve-teacher", ACCENT),
        ("Stdio JSON-RPC", "propose -> complete", PURPLE),
        ("Student Binary", "--self-play", ACCENT),
        ("RLVR Oracle", "VM == JIT + Lean", GREEN),
        ("5-Artifact Bundle", "ruchy rs lean rt yaml", AMBER),
    ];
    let pad = 12.0;
    let box_w = ((w - 40.0) - pad * 4.0) / 5.0;
    for (i, (title, sub, col)) in stages.iter().enumerate() {
        let x = 20.0 + (i as f32) * (box_w + pad);
        c.fill_rect(Rect::new(x, 54.0, box_w, 68.0), CARD);
        c.stroke_rect(Rect::new(x, 54.0, box_w, 68.0), *col, 2.0);
        c.draw_text(title, Point::new(x + 8.0, 78.0), &ts(12.5, TEXT));
        c.draw_text(sub, Point::new(x + 8.0, 100.0), &ts(10.5, MUTED));
    }

    // Verified receipt KPIs
    c.fill_rect(Rect::new(20.0, 140.0, w - 40.0, 150.0), CARD);
    c.stroke_rect(Rect::new(20.0, 140.0, w - 40.0, 150.0), BORDER, 1.0);
    let promoted_lbl = if d.sp_promoted { "PROMOTED" } else { "HELD" };
    let parity_lbl = if d.sp_hosts_bit_exact {
        "BIT-EXACT (intel x86_64 == gx10 aarch64)"
    } else {
        "PENDING"
    };
    let rows = [
        format!(
            "Receipt Date: {}   |   Rounds: {}   |   Bundles: {}   |   Emitted Files: {}",
            d.sp_date, d.sp_rounds, d.sp_bundles, d.sp_files
        ),
        format!(
            "Held-Out Loss: {:.6} -> {:.6}   |   Status: {}",
            d.sp_loss_before, d.sp_loss_after, promoted_lbl
        ),
        format!(
            "out.apr SHA-256: {}   |   triples.jsonl SHA-256: {}",
            short_sha(&d.sp_apr_sha),
            short_sha(&d.sp_triples_sha)
        ),
        format!("Cross-Arch Verification: {}", parity_lbl),
    ];
    for (i, line) in rows.iter().enumerate() {
        let col = if i == 3 && d.sp_hosts_bit_exact {
            GREEN
        } else {
            TEXT
        };
        c.draw_text(
            line,
            Point::new(34.0, 170.0 + (i as f32) * 28.0),
            &ts(12.5, col),
        );
    }
}

fn draw_panel_scorecard(c: &mut RecordingCanvas, d: &DashboardData, w: f32, _h: f32) {
    c.draw_text(
        "Panel 2: N=300 Paired McNemar Sealed-Test Scorecard (FALSIFY-RUCHY-01)",
        Point::new(20.0, 30.0),
        &ts(16.0, TEXT),
    );
    let (verdict, delta_pp, pval) = mcnemar_verdict(d.sc_n_tasks, d.sc_b, d.sc_c);
    let badge_col = if verdict == "PASS" { GREEN } else { AMBER };

    c.fill_rect(Rect::new(20.0, 50.0, 240.0, 44.0), CARD);
    c.stroke_rect(Rect::new(20.0, 50.0, 240.0, 44.0), badge_col, 2.0);
    c.draw_text(
        &format!("VERDICT: {verdict}"),
        Point::new(34.0, 77.0),
        &ts(14.0, badge_col),
    );

    let counts = format!(
        "N={} tasks (K={} hidden) | b={} c={}",
        d.sc_n_tasks, d.sc_k_hidden, d.sc_b, d.sc_c
    );
    let result = format!("delta={delta_pp:+.2}pp | exact 1-sided p={pval:.5}");
    c.draw_text(&counts, Point::new(280.0, 68.0), &ts(12.5, TEXT));
    c.draw_text(&result, Point::new(280.0, 88.0), &ts(12.5, TEXT));

    // Bars for Control vs Trained (pass@1 and pass@5)
    c.fill_rect(Rect::new(20.0, 112.0, w - 40.0, 175.0), CARD);
    c.stroke_rect(Rect::new(20.0, 112.0, w - 40.0, 175.0), BORDER, 1.0);
    let n_f = d.sc_n_tasks.max(1) as f32;
    let items = [
        ("Control M0 pass@1 (grammar+random)", d.sc_ctrl_p1, MUTED),
        ("Trained M1 pass@1 (primary gate)", d.sc_trn_p1, ACCENT),
        ("Control M0 pass@5 (reported only)", d.sc_ctrl_p5, MUTED),
        ("Trained M1 pass@5 (reported only)", d.sc_trn_p5, PURPLE),
    ];
    let passed: Vec<_> = items
        .iter()
        .map(|i| format!("{}/{}", i.1, d.sc_n_tasks))
        .collect();
    let left = 290.0;
    let bar_max = (w - left - room(&passed, 11.0) - 40.0).max(80.0);
    for (i, (label, val, col)) in items.iter().enumerate() {
        let y = 134.0 + (i as f32) * 34.0;
        c.draw_text(label, Point::new(34.0, y + 14.0), &ts(12.0, TEXT));
        c.fill_rect(Rect::new(left, y, bar_max, 18.0), BG);
        let bw = ((*val as f32) / n_f * bar_max).max(2.0);
        c.fill_rect(Rect::new(left, y, bw, 18.0), *col);
        c.draw_text(
            &passed[i],
            Point::new(left + bw + 6.0, y + 13.0),
            &ts(11.0, TEXT),
        );
    }
    let sha_line = format!(
        "Commitment SHA-256: {}   |   M1 APR v2 SHA-256: {}",
        short_sha(&d.sc_commit_sha),
        short_sha(&d.sc_m1_sha)
    );
    c.draw_text(&sha_line, Point::new(20.0, 312.0), &ts(11.5, MUTED));
}

fn draw_panel_speedup(
    c: &mut RecordingCanvas,
    d: &DashboardData,
    w: f32,
    _h: f32,
    arch_idx: u32,
    _hover_x: f32,
    hover_y: f32,
) {
    let (arch_lbl, rows) = if arch_idx == 1 {
        ("aarch64 (gx10)", &d.kernels_arm)
    } else {
        ("x86_64 (intel, Lean 4.15.0 --prove)", &d.kernels_x64)
    };
    c.draw_text(
        &format!("Panel 3: Ruchy vs Idiomatic Rust Speedup — {arch_lbl}"),
        Point::new(20.0, 30.0),
        &ts(16.0, TEXT),
    );
    let max_x = 3.5_f32;
    let figures = |r: &KernelRow| {
        let times = format!("{:.1}ms vs {:.1}ms", r.ruchy_ms, r.idiomatic_ms);
        format!("{:.2}x ({times})", r.vs_idiomatic)
    };
    let names: Vec<_> = rows
        .iter()
        .map(|r| format!("{} ({})", r.id, r.proved))
        .collect();
    let figures: Vec<_> = rows.iter().map(figures).collect();
    let bar_x = 32.0 + room(&names, 11.5);
    let bar_w = (w - bar_x - room(&figures, 11.0) - 30.0).max(20.0);
    // 1.0x parity reference line
    let ref_x = bar_x + (1.0 / max_x) * bar_w;
    c.fill_rect(
        Rect::new(ref_x, 48.0, 1.5, (rows.len() as f32) * 28.0 + 8.0),
        AMBER,
    );

    for (i, r) in rows.iter().enumerate() {
        let y = 54.0 + (i as f32) * 28.0;
        let hovered = hover_y >= y && hover_y <= y + 24.0;
        if hovered {
            c.fill_rect(Rect::new(16.0, y - 2.0, w - 32.0, 24.0), CARD);
        }
        c.draw_text(&names[i], Point::new(22.0, y + 14.0), &ts(11.5, TEXT));
        let ratio = (r.vs_idiomatic as f32).clamp(0.05, max_x);
        let col = if r.vs_idiomatic >= 0.98 { GREEN } else { AMBER };
        c.fill_rect(
            Rect::new(bar_x, y + 2.0, (ratio / max_x) * bar_w, 16.0),
            col,
        );
        c.draw_text(
            &figures[i],
            Point::new(bar_x + bar_w + 10.0, y + 14.0),
            &ts(11.0, MUTED),
        );
    }
}

fn draw_panel_determinism(
    c: &mut RecordingCanvas,
    d: &DashboardData,
    w: f32,
    _h: f32,
    arch_idx: u32,
) {
    let (arch_lbl, rows) = if arch_idx == 1 {
        ("aarch64 (gx10)", &d.jit_arm)
    } else {
        ("x86_64 (intel)", &d.jit_x64)
    };
    c.draw_text(
        &format!("Panel 4: Native JIT & Transpiled Rust Baseline Receipt — {arch_lbl}"),
        Point::new(20.0, 30.0),
        &ts(16.0, TEXT),
    );
    c.fill_rect(Rect::new(20.0, 52.0, w - 40.0, 210.0), CARD);
    c.stroke_rect(Rect::new(20.0, 52.0, w - 40.0, 210.0), BORDER, 1.0);
    c.draw_text("Benchmark", Point::new(34.0, 76.0), &ts(12.0, ACCENT));
    c.draw_text("VM (ms)", Point::new(360.0, 76.0), &ts(12.0, ACCENT));
    c.draw_text("JIT (ms)", Point::new(450.0, 76.0), &ts(12.0, ACCENT));
    c.draw_text("Rust (ms)", Point::new(540.0, 76.0), &ts(12.0, ACCENT));
    c.draw_text("JIT/VM", Point::new(630.0, 76.0), &ts(12.0, ACCENT));
    for (i, r) in rows.iter().take(6).enumerate() {
        let y = 104.0 + (i as f32) * 26.0;
        let name = r.file.rsplit('/').next().unwrap_or(&r.file);
        c.draw_text(name, Point::new(34.0, y), &ts(11.5, TEXT));
        c.draw_text(
            &format!("{:.2}", r.vm_ms),
            Point::new(360.0, y),
            &ts(11.5, MUTED),
        );
        c.draw_text(
            &format!("{:.2}", r.jit_ms),
            Point::new(450.0, y),
            &ts(11.5, GREEN),
        );
        c.draw_text(
            &format!("{:.2}", r.rust_ms),
            Point::new(540.0, y),
            &ts(11.5, TEXT),
        );
        c.draw_text(
            &format!("{:.2}x", r.jit_speedup),
            Point::new(630.0, y),
            &ts(11.5, AMBER),
        );
    }
}

fn color_css(c: Color) -> String {
    format!(
        "rgba({},{},{},{:.3})",
        (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        c.a.clamp(0.0, 1.0)
    )
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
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

/// XML-escape untrusted text for both SVG attribute and text-node positions.
#[must_use]
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Encode `Vec<DrawCommand>` to compact JSON for zero-stub Canvas2D replay.
#[must_use]
pub fn encode_commands_json(cmds: &[DrawCommand]) -> String {
    let mut out = String::with_capacity(cmds.len() * 72 + 2);
    out.push('[');
    let mut first = true;
    for cmd in cmds {
        let entry = match cmd {
            DrawCommand::Rect { bounds, style, .. } => {
                let fill = style.fill.map(color_css);
                let stroke = style.stroke.as_ref().map(|s| (color_css(s.color), s.width));
                let mut s = format!(
                    "{{\"t\":\"rect\",\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}",
                    bounds.x, bounds.y, bounds.width, bounds.height
                );
                if let Some(f) = fill {
                    let _ = write!(s, ",\"f\":{}", json_escape(&f));
                }
                if let Some((sc, sw)) = stroke {
                    let _ = write!(s, ",\"s\":{},\"sw\":{:.1}", json_escape(&sc), sw);
                }
                s.push('}');
                Some(s)
            }
            DrawCommand::Text {
                content,
                position,
                style,
                ..
            } => Some(format!(
                "{{\"t\":\"text\",\"x\":{:.1},\"y\":{:.1},\"sz\":{:.1},\"c\":{},\"txt\":{}}}",
                position.x,
                position.y,
                style.size,
                json_escape(&color_css(style.color)),
                json_escape(content),
            )),
            _ => None,
        };
        if let Some(e) = entry {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&e);
        }
    }
    out.push(']');
    out
}

/// Export the exact same `Vec<DrawCommand>` stream as a standalone XML-safe SVG document.
#[must_use]
pub fn encode_commands_svg(cmds: &[DrawCommand], width: f32, height: f32) -> String {
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.0}\" height=\"{:.0}\" viewBox=\"0 0 {:.0} {:.0}\">",
        width.max(320.0),
        height.max(240.0),
        width.max(320.0),
        height.max(240.0)
    );
    for cmd in cmds {
        match cmd {
            DrawCommand::Rect { bounds, style, .. } => {
                let fill = style.fill.map_or_else(|| "none".into(), color_css);
                let (stroke, sw) = style
                    .stroke
                    .as_ref()
                    .map_or_else(|| ("none".into(), 0.0), |s| (color_css(s.color), s.width));
                let _ = write!(
                    out,
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\"/>",
                    bounds.x, bounds.y, bounds.width, bounds.height, xml_escape(&fill), xml_escape(&stroke), sw
                );
            }
            DrawCommand::Text {
                content,
                position,
                style,
                ..
            } => {
                let _ = write!(
                    out,
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-family=\"monospace\" font-size=\"{:.1}\" fill=\"{}\">{}</text>",
                    position.x,
                    position.y,
                    style.size,
                    xml_escape(&color_css(style.color)),
                    xml_escape(content)
                );
            }
            _ => {}
        }
    }
    out.push_str("</svg>");
    out
}

thread_local! {
    static DATA: RefCell<DashboardData> = RefCell::new(DashboardData::default());
    static IN_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn alloc_input(len: u32) -> *mut u8 {
    IN_BUF.with(|b| {
        let mut v = b.borrow_mut();
        v.resize(len as usize, 0);
        v.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn load_manifest(len: u32) -> u32 {
    IN_BUF.with(|b| {
        let v = b.borrow();
        let slice = &v[..(len as usize).min(v.len())];
        if let Ok(text) = std::str::from_utf8(slice) {
            let parsed = parse_manifest(text);
            let n_k = parsed.kernels_x64.len() as u32;
            DATA.with(|d| *d.borrow_mut() = parsed);
            n_k
        } else {
            0
        }
    })
}

#[no_mangle]
pub extern "C" fn render_panel(
    panel_id: u32,
    width: f32,
    height: f32,
    arch_idx: u32,
    hover_x: f32,
    hover_y: f32,
) -> u32 {
    let json = DATA.with(|d| {
        let cmds = build_panel_commands(
            &d.borrow(),
            panel_id,
            width,
            height,
            arch_idx,
            hover_x,
            hover_y,
        );
        encode_commands_json(&cmds)
    });
    let bytes = json.into_bytes();
    let len = bytes.len() as u32;
    OUT_BUF.with(|b| *b.borrow_mut() = bytes);
    len
}

#[no_mangle]
pub extern "C" fn export_panel_svg(panel_id: u32, width: f32, height: f32, arch_idx: u32) -> u32 {
    let svg = DATA.with(|d| {
        let cmds = build_panel_commands(&d.borrow(), panel_id, width, height, arch_idx, -1.0, -1.0);
        encode_commands_svg(&cmds, width, height)
    });
    let bytes = svg.into_bytes();
    let len = bytes.len() as u32;
    OUT_BUF.with(|b| *b.borrow_mut() = bytes);
    len
}

#[no_mangle]
pub extern "C" fn out_buf_ptr() -> *const u8 {
    OUT_BUF.with(|b| b.borrow().as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
build_commit=abc123456789\n\
sp_date=2026-12-23\n\
sp_rounds=6\n\
sp_bundles=6\n\
sp_files=30\n\
sp_promoted=true\n\
sp_loss_before=4.859443\n\
sp_loss_after=4.857834\n\
sp_apr_sha=6527f11469c8e935f8232ecf644e4c092a5ca71323f9a3c338cb958f49c4f66b\n\
sp_triples_sha=589adcb7de0d80671e4f0529764c6ee9ace1d00e95e8a04316392615a90d9d5a\n\
sp_hosts_bit_exact=true\n\
sc_n_tasks=300\n\
sc_k_hidden=8\n\
sc_ctrl_p1=0\n\
sc_trn_p1=0\n\
sc_ctrl_p5=0\n\
sc_trn_p5=0\n\
sc_b=0\n\
sc_c=0\n\
sc_commit_sha=c39d4530f4a7acae5dbb47cfefb38a31cef7d0810dfc70782789d44011c7772f\n\
sc_m1_sha=5023cf8289dfc9252f7ce456102fe095e40f31a93a4d2225e49daec401b8e0fb\n\
K64|gather_hot|2/5|17.755|34.753|39.914|1.96|2.25\n\
KARM|gather_hot|0/5|21.100|30.000|24.000|1.42|1.14\n\
J64|corpus/loop.ruchy|771.34|59.33|10.35|13.00\n\
JARM|corpus/loop.ruchy|612.00|48.00|8.10|12.75\n\
R4|parse-large|0.0708|0.0697|1.016\n\
R4N|arm64 host, 2026-12-24, quiet, rustc 1.100.1, and as long as the build script allows with some\n";

    #[test]
    fn falsify_pages_01_all_6_panels_render_and_mutation_changes_output() {
        let d1 = parse_manifest(SAMPLE);
        let d2 =
            parse_manifest(&SAMPLE.replace("sp_loss_after=4.857834", "sp_loss_after=1.234567"));
        for p in 0..6 {
            let cmds = build_panel_commands(&d1, p, 900.0, 380.0, 0, 100.0, 80.0);
            assert!(!cmds.is_empty(), "panel {p} must emit commands");
            let json = encode_commands_json(&cmds);
            assert!(json.starts_with('[') && json.ends_with(']'));
            let svg = encode_commands_svg(&cmds, 900.0, 380.0);
            assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>"));
        }
        let j1 = encode_commands_json(&build_panel_commands(&d1, 0, 900.0, 380.0, 0, 0.0, 0.0));
        let j2 = encode_commands_json(&build_panel_commands(&d2, 0, 900.0, 380.0, 0, 0.0, 0.0));
        assert_ne!(j1, j2, "mutating receipt value must change rendered output");
    }

    #[test]
    fn falsify_pages_02_exact_mcnemar_matches_borderline_and_degenerate_cases() {
        // Degenerate baseline 0/300 vs 0/300 -> PIVOT_REQUIRED
        let (v0, d0, p0) = mcnemar_verdict(300, 0, 0);
        assert_eq!(v0, "PIVOT_REQUIRED");
        assert_eq!(d0, 0.0);
        assert_eq!(p0, 1.0);
        // Fable52 borderline case: b=62, c=38 -> exact p=0.01049 >= 0.01 -> PIVOT_REQUIRED
        let (vb, _, pb) = mcnemar_verdict(300, 62, 38);
        assert_eq!(vb, "PIVOT_REQUIRED");
        assert!(pb > 0.01 && pb < 0.011, "expected ~0.01049, got {pb}");
        // Genuine significant gain: b=45, c=15 -> +10pp, p < 0.001 -> PASS
        let (vp, dp, pp) = mcnemar_verdict(300, 45, 15);
        assert_eq!(vp, "PASS");
        assert!((dp - 10.0).abs() < 1e-9);
        assert!(pp < 0.001);
    }

    #[test]
    fn falsify_pages_03_svg_escapes_hostile_strings() {
        let mut d = parse_manifest(SAMPLE);
        d.build_commit = "<script>alert(\"x\" & 'y')</script>".into();
        let cmds = build_panel_commands(&d, 0, 900.0, 380.0, 0, 0.0, 0.0);
        let svg = encode_commands_svg(&cmds, 900.0, 380.0);
        assert!(!svg.contains("<script>"), "raw <script> leaked into SVG");
        assert!(svg.contains("&lt;script&gt;"));
    }

    /// The sample with large counts and times, and with as many rows and names at
    /// least as long as the receipts have.
    fn large() -> String {
        let line = |l: &str| match l.split_once('=') {
            Some((k, v)) if v.parse::<u32>().is_ok() => format!("{k}=9999\n"),
            Some(_) => format!("{l}\n"),
            None => {
                let mut f: Vec<_> = l.split('|').map(str::to_string).collect();
                let (rows, long) = match f[0].as_str() {
                    "K64" | "KARM" => (10, 30),
                    "R4" => (12, 30),
                    "R4N" => (5, 114),
                    _ => (4, 52),
                };
                f[1] = format!("{:_<long$}", f[1]);
                for x in f[2..].iter_mut().filter(|x| x.contains('.')) {
                    *x = "123456.78".into();
                }
                format!("{}\n", f.join("|")).repeat(rows)
            }
        };
        SAMPLE.lines().map(line).collect()
    }

    /// At the least width of the page, and with large figures, each text is whole:
    /// inside the chart and each box it touches, not covered by a later shape or text.
    #[test]
    fn every_text_fits() {
        assert!(include_str!("../index.html").contains(" min-width: 860px; height: 420px;"));
        let apart = |a: &Rect, b: &Rect| {
            let x = a.x >= b.x + b.width || b.x >= a.x + a.width;
            x || a.y >= b.y + b.height || b.y >= a.y + a.height
        };
        let holds = |a: &Rect, x: f32, y: f32| {
            (a.x..=a.x + a.width).contains(&x) && (a.y..=a.y + a.height).contains(&y)
        };
        let chart = Rect::new(0.0, 0.0, 860.0, 420.0);
        let large = large();
        let pages = [SAMPLE, &large]
            .into_iter()
            .flat_map(|t| (0..24).map(move |i| (t, i)));
        for (text, i) in pages {
            let (panel, arch, pointer) = (i / 4, i % 2, (i / 2 % 2) as f32 * 100.0);
            let data = parse_manifest(text);
            let (mut texts, mut boxes): (Vec<Rect>, Vec<Rect>) = (Vec::new(), Vec::new());
            for command in &build_panel_commands(&data, panel, 860.0, 420.0, arch, pointer, pointer)
            {
                if let DrawCommand::Rect { bounds, .. } = command {
                    assert!(
                        texts.iter().all(|t| apart(t, bounds)),
                        "panel {panel}: {bounds:?}"
                    );
                    // a bar is no box: its text may stand beside it
                    if bounds.height > 30.0 && bounds.width > 30.0 {
                        boxes.push(*bounds);
                    }
                }
                if let DrawCommand::Text {
                    content,
                    position: p,
                    style,
                } = command
                {
                    let wide = content.chars().count() as f32 * style.size * 0.602;
                    // a letter reaches 0.75 em above the line and 0.24 em below it
                    let t = Rect::new(p.x, p.y - 0.75 * style.size, wide, 0.99 * style.size);
                    let end = (t.x + t.width, t.y + t.height);
                    let whole = |b: &Rect| holds(b, t.x, t.y) && holds(b, end.0, end.1);
                    let mut near = boxes.iter().filter(|b| !apart(&t, b));
                    let fits = whole(&chart) && near.all(whole);
                    let free = texts.iter().all(|o| apart(&t, o));
                    assert!(fits && free, "panel {panel}: {content} at {t:?}");
                    texts.push(t);
                }
            }
            // title and foot, and each text of the panel: none is missing
            let (kernels, benchmarks, programs, notes) =
                [(1, 1, 1, 1), (10, 4, 12, 5)][usize::from(text != SAMPLE)];
            let best = [3, 4 + notes + 2 * programs][arch as usize];
            let all = [16, 14, 2 + 2 * kernels, 7 + 5 * benchmarks, best, 20];
            assert_eq!(texts.len(), all[panel as usize], "texts of panel {panel}");
        }
    }
}
