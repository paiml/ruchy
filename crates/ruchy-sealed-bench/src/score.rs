//! Unbiased Chen et al. `pass@k` estimator, suite scorecard, and JSON/Markdown renderers.

use crate::error::BenchError;
use crate::tasks::{SealedTask, TargetKind};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Outcome of one evaluation trial for a sealed benchmark task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrialOutcome {
    /// Sealed task slug.
    pub task_id: String,
    /// Target backend of the trial (must match the task's target).
    pub target: TargetKind,
    /// Whether the candidate passed all deterministic test vectors / proof checks.
    pub passed: bool,
    /// Whether the model's chain-of-thought output satisfied the schema contract.
    pub cot_valid: bool,
    /// Wall-clock evaluation latency in milliseconds.
    pub latency_ms: u64,
}

/// Aggregated scorecard metrics for one target backend.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetSummary {
    /// Target backend.
    pub target: TargetKind,
    /// Number of suite tasks for this target.
    pub tasks: usize,
    /// Total trials evaluated for this target.
    pub trials: usize,
    /// Passing trials for this target.
    pub passed_trials: usize,
    /// Mean unbiased `pass@1` across tasks in this target.
    pub pass_at_1: f64,
    /// Mean unbiased `pass@k` across tasks in this target.
    pub pass_at_k: f64,
    /// Fraction of trials with valid chain-of-thought schema.
    pub cot_schema_rate: f64,
    /// Mean trial latency in milliseconds.
    pub mean_latency_ms: f64,
}

/// Complete 5-target sealed benchmark scorecard.
#[derive(Debug, Clone, PartialEq)]
pub struct SuiteScorecard {
    /// `k` parameter used for `pass@k`.
    pub k: usize,
    /// Total number of tasks scored.
    pub total_tasks: usize,
    /// Total number of trials scored.
    pub total_trials: usize,
    /// Per-target breakdown in canonical `TargetKind::ALL` order.
    pub per_target: Vec<TargetSummary>,
    /// Macro-averaged `pass@1` across all suite tasks.
    pub composite_pass_at_1: f64,
    /// Macro-averaged `pass@k` across all suite tasks.
    pub composite_pass_at_k: f64,
    /// Overall chain-of-thought schema validity rate across all trials.
    pub cot_schema_rate: f64,
}

/// Maximum number of target rows emitted by renderers.
pub const MAX_RENDER_TARGETS: usize = 256;
/// Maximum byte length of rendered JSON/Markdown reports (4 MiB).
pub const MAX_RENDER_BYTES: usize = 4 * 1024 * 1024;

/// Unbiased Chen et al. (2021) `pass@k` estimator: `1 - C(n - c, k) / C(n, k)`.
///
/// Uses `O(min(k, c))` log-space symmetry via `ln_1p` and `exp_m1` to avoid
/// catastrophic cancellation and overflow across large `n` and `k`.
pub fn pass_at_k(n: usize, c: usize, k: usize) -> Result<f64, BenchError> {
    if k == 0 || n < k || c > n {
        return Err(BenchError::InvalidPassAtK { n, c, k });
    }
    if c == 0 {
        return Ok(0.0);
    }
    if n - c < k {
        return Ok(1.0);
    }
    if k == 1 {
        return Ok((c as f64) / (n as f64));
    }
    let (outer, sub) = if k <= c { (k, c) } else { (c, k) };
    let mut log_fail = 0.0_f64;
    for i in 0..outer {
        log_fail += (-(sub as f64) / ((n - i) as f64)).ln_1p();
        if log_fail <= -50.0 {
            return Ok(1.0);
        }
    }
    Ok((-log_fail.exp_m1()).clamp(0.0, 1.0))
}

#[derive(Default)]
struct TaskAcc {
    n: usize,
    c: usize,
    cot_ok: usize,
    latency_sum: u128,
}

/// Score `trials` against `suite` using unbiased `pass@1` and `pass@k`.
pub fn score_trials(
    suite: &[SealedTask],
    trials: &[TrialOutcome],
    k: usize,
) -> Result<SuiteScorecard, BenchError> {
    if suite.is_empty() {
        return Err(BenchError::EmptySuite);
    }
    if k == 0 {
        return Err(BenchError::InvalidPassAtK { n: 0, c: 0, k: 0 });
    }

    let mut task_targets: BTreeMap<&str, TargetKind> = BTreeMap::new();
    for t in suite {
        if task_targets.insert(t.id.as_str(), t.target).is_some() {
            return Err(BenchError::DuplicateTaskId(t.id.clone()));
        }
    }

    let per_task = collect_task_stats(&task_targets, trials)?;

    let mut per_target = Vec::with_capacity(TargetKind::ALL.len());
    let mut all_p1 = 0.0_f64;
    let mut all_pk = 0.0_f64;
    let mut total_cot_ok: usize = 0;

    for target in TargetKind::ALL {
        let summary = summarize_target(target, suite, &per_task, k, &mut all_p1, &mut all_pk)?;
        total_cot_ok += per_task
            .iter()
            .filter(|(id, _)| task_targets.get(**id) == Some(&target))
            .map(|(_, a)| a.cot_ok)
            .sum::<usize>();
        per_target.push(summary);
    }

    let total_tasks = suite.len();
    let total_trials = trials.len();
    let cot_schema_rate = if total_trials == 0 {
        0.0
    } else {
        (total_cot_ok as f64) / (total_trials as f64)
    };

    Ok(SuiteScorecard {
        k,
        total_tasks,
        total_trials,
        per_target,
        composite_pass_at_1: all_p1 / (total_tasks as f64),
        composite_pass_at_k: all_pk / (total_tasks as f64),
        cot_schema_rate,
    })
}

fn collect_task_stats<'a>(
    task_targets: &BTreeMap<&'a str, TargetKind>,
    trials: &'a [TrialOutcome],
) -> Result<BTreeMap<&'a str, TaskAcc>, BenchError> {
    let mut per_task: BTreeMap<&'a str, TaskAcc> = BTreeMap::new();
    for tr in trials {
        let Some(&expected) = task_targets.get(tr.task_id.as_str()) else {
            return Err(BenchError::UnknownTaskId(tr.task_id.clone()));
        };
        if tr.target != expected {
            return Err(BenchError::TargetMismatch {
                task_id: tr.task_id.clone(),
                expected: expected.as_str(),
                got: tr.target.as_str(),
            });
        }
        let acc = per_task.entry(tr.task_id.as_str()).or_default();
        acc.n += 1;
        acc.c += usize::from(tr.passed);
        acc.cot_ok += usize::from(tr.cot_valid);
        acc.latency_sum += u128::from(tr.latency_ms);
    }
    Ok(per_task)
}

fn summarize_target(
    target: TargetKind,
    suite: &[SealedTask],
    per_task: &BTreeMap<&str, TaskAcc>,
    k: usize,
    all_p1: &mut f64,
    all_pk: &mut f64,
) -> Result<TargetSummary, BenchError> {
    let mut tasks = 0usize;
    let mut trials = 0usize;
    let mut passed_trials = 0usize;
    let mut cot_ok = 0usize;
    let mut latency_sum = 0u128;
    let mut sum_p1 = 0.0_f64;
    let mut sum_pk = 0.0_f64;

    for t in suite.iter().filter(|t| t.target == target) {
        let acc = per_task
            .get(t.id.as_str())
            .ok_or_else(|| BenchError::InsufficientTrials {
                task_id: t.id.clone(),
                got: 0,
                required: k,
            })?;
        if acc.n < k {
            return Err(BenchError::InsufficientTrials {
                task_id: t.id.clone(),
                got: acc.n,
                required: k,
            });
        }
        let p1 = pass_at_k(acc.n, acc.c, 1)?;
        let pk = pass_at_k(acc.n, acc.c, k)?;
        tasks += 1;
        trials += acc.n;
        passed_trials += acc.c;
        cot_ok += acc.cot_ok;
        latency_sum += acc.latency_sum;
        sum_p1 += p1;
        sum_pk += pk;
        *all_p1 += p1;
        *all_pk += pk;
    }

    let (pass_at_1, pass_at_k_mean) = if tasks == 0 {
        (0.0, 0.0)
    } else {
        (sum_p1 / (tasks as f64), sum_pk / (tasks as f64))
    };
    let (cot_schema_rate, mean_latency_ms) = if trials == 0 {
        (0.0, 0.0)
    } else {
        (
            (cot_ok as f64) / (trials as f64),
            (latency_sum as f64) / (trials as f64),
        )
    };

    Ok(TargetSummary {
        target,
        tasks,
        trials,
        passed_trials,
        pass_at_1,
        pass_at_k: pass_at_k_mean,
        cot_schema_rate,
        mean_latency_ms,
    })
}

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

/// Escape a string per RFC 8259 JSON string rules, also escaping DEL, C1 controls,
/// Unicode line separators, and Bidi controls as `\uXXXX`.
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

/// Sanitize a string for safe inclusion inside a GFM/CommonMark table cell.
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

fn fmt_json_f64(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.6}")
    } else {
        "null".to_string()
    }
}

fn fmt_md_pct(v: f64) -> String {
    let scaled = v * 100.0;
    if scaled.is_finite() {
        format!("{scaled:.2}%")
    } else {
        "n/a".to_string()
    }
}

fn fmt_md_ms(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.1} ms")
    } else {
        "n/a".to_string()
    }
}

/// Render a canonical RFC 8259 JSON scorecard (capped at `MAX_RENDER_TARGETS` / `MAX_RENDER_BYTES`).
pub fn render_json_scorecard(card: &SuiteScorecard) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        "{{\"k\":{},\"total_tasks\":{},\"total_trials\":{},\"composite_pass_at_1\":{},\"composite_pass_at_k\":{},\"cot_schema_rate\":{},\"per_target\":[",
        card.k,
        card.total_tasks,
        card.total_trials,
        fmt_json_f64(card.composite_pass_at_1),
        fmt_json_f64(card.composite_pass_at_k),
        fmt_json_f64(card.cot_schema_rate),
    );
    for (i, t) in card.per_target.iter().take(MAX_RENDER_TARGETS).enumerate() {
        if out.len() >= MAX_RENDER_BYTES.saturating_sub(256) {
            break;
        }
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "{{\"target\":{},\"tasks\":{},\"trials\":{},\"passed_trials\":{},\"pass_at_1\":{},\"pass_at_k\":{},\"cot_schema_rate\":{},\"mean_latency_ms\":{}}}",
            escape_json_str(t.target.as_str()),
            t.tasks,
            t.trials,
            t.passed_trials,
            fmt_json_f64(t.pass_at_1),
            fmt_json_f64(t.pass_at_k),
            fmt_json_f64(t.cot_schema_rate),
            fmt_json_f64(t.mean_latency_ms),
        );
    }
    out.push_str("]}");
    out
}

/// Render a sanitized CommonMark leaderboard table for `card`.
pub fn render_markdown_leaderboard(card: &SuiteScorecard) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Composite pass@1: {} | pass@{}: {} | CoT schema: {} ({} tasks, {} trials)\n",
        fmt_md_pct(card.composite_pass_at_1),
        card.k,
        fmt_md_pct(card.composite_pass_at_k),
        fmt_md_pct(card.cot_schema_rate),
        card.total_tasks,
        card.total_trials
    );
    let _ = writeln!(
        out,
        "| Target | Tasks | Trials | pass@1 | pass@{} | CoT Schema | Mean Latency |",
        card.k
    );
    out.push_str("|---|---:|---:|---:|---:|---:|---:|\n");
    for t in card.per_target.iter().take(MAX_RENDER_TARGETS) {
        if out.len() >= MAX_RENDER_BYTES.saturating_sub(256) {
            break;
        }
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            sanitize_md_cell(t.target.as_str()),
            t.tasks,
            t.trials,
            fmt_md_pct(t.pass_at_1),
            fmt_md_pct(t.pass_at_k),
            fmt_md_pct(t.cot_schema_rate),
            fmt_md_ms(t.mean_latency_ms)
        );
    }
    out
}
