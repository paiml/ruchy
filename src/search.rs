//! Looking for the recipe that makes a program fastest via beam search with
//! adaptive confidence-interval gating against `plain` and structural-enabler
//! retention.
//!
//! Each step is proven by Lean and timed directly against `plain` using
//! progressive paired runs (`compare_adaptive`: 6 -> 13 -> 25 pairs).
//! A non-enabler step advances only if its 95% CI lower bound exceeds
//! `1.0 + margin` (or `parent.est_low * (1.0 + margin)` when the parent
//! already won, escalating adaptive sampling across that gate). Non-regressing
//! structural enablers (`inline`, `fuse`) that unlock new legal moves reserve
//! up to `enabler_slots` beam slots (capped at `beam / 2` when winners exist)
//! so compound multi-step wins are not pruned early. Top finalists are
//! confirmed against `plain` with `LONG` and ranked by conservative `LONG.low`.

use crate::clock::{compare, compare_adaptive, lasts, Timing, DIFFER, FAULT, LONG, TOO_SHORT};
use crate::ir::Module;
use crate::judge::{program, version, Folder, Program, Verdict, MARGIN};
use crate::recipe::{apply, Step, What};
use crate::rewrite::{calls, pairs, unjammed_nests};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The numbers of turns that are tried for `jam`.
const TURNS: [u32; 4] = [2, 4, 8, 16];
/// How many versions are proven and built at a time.
const AT_ONCE: usize = 3;

/// Configuration for beam search with CI gating.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SearchConfig {
    pub beam: usize,
    pub max_depth: usize,
    pub max_tries: usize,
    pub max_seconds: u64,
    pub margin: f64,
    pub enabler_slots: usize,
    pub enabler_high_floor: f64,
    pub finalists: usize,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            beam: 4,
            max_depth: 4,
            max_tries: 48,
            max_seconds: 180,
            margin: MARGIN,
            enabler_slots: 2,
            enabler_high_floor: 0.95,
            finalists: 3,
        }
    }
}

/// Hears what came of a try.
type Tell<'a> = dyn FnMut(&[Step], &Verdict) -> Result<(), String> + 'a;

/// One beam state (a proven, built recipe version).
#[derive(Clone)]
struct Node {
    steps: Vec<Step>,
    module: Module,
    made: PathBuf,
    proof_seconds: f64,
    pile: bool,
    est_ratio: f64,
    est_low: f64,
    nests_count: usize,
    pairs_count: usize,
}

/// Whether what a proven version did cannot be, so that nothing here is to be
/// believed: it gives something else, or stops where the plain program does
/// not. With calls that `pile` up it may stop at the limit on them.
fn broken(what: &str, pile: bool) -> bool {
    what.starts_with(DIFFER) || what == FAULT && !pile
}

/// Candidate single-step moves from `module`: legal `inline`, legal `fuse`,
/// and `jam` on unjammed loop nests (innermost-first), structurally skipping
/// already-jammed outer loops and generated scalar tail loops.
/// Refused `jam` moves are kept so `collect_candidates` can report why the
/// rewrite was refused.
fn legal_moves(module: &Module) -> Vec<Step> {
    let mut out = Vec::new();
    for step in calls(module) {
        if apply(module, std::slice::from_ref(&step)).is_ok() {
            out.push(step);
        }
    }
    for step in pairs(module) {
        if apply(module, std::slice::from_ref(&step)).is_ok() {
            out.push(step);
        }
    }
    for (func, which) in unjammed_nests(module).into_iter().rev() {
        for turns in TURNS {
            out.push(Step {
                func: func.clone(),
                what: What::Jam(which, turns),
            });
        }
    }
    out
}

fn is_structural_step(step: &Step) -> bool {
    matches!(step.what, What::Inline(_) | What::Fuse(_, _))
}

/// The best recipe, or none, and what came of it; `tell` hears of every try.
pub(crate) fn search_with(
    plain: &Program,
    file: &str,
    cfg: SearchConfig,
    tell: &mut Tell,
) -> Result<(Vec<Step>, Verdict), String> {
    if legal_moves(&plain.module).is_empty() {
        return Ok(Default::default());
    }
    let dir = Folder::new()?;
    let before = program(&dir.0, "plain", plain, file)?;
    if !lasts(&before)? {
        let note = Some(TOO_SHORT.to_string());
        let verdict = Verdict::default();
        return Ok((Vec::new(), Verdict { note, ..verdict }));
    }
    let mut files = 0usize;
    let mut prove_batch = |batch: &[Vec<Step>]| -> Result<Vec<(Verdict, Option<PathBuf>)>, String> {
        files += batch.len();
        let name = |k: usize| format!("fast-{}", files - k);
        let made = all(plain, batch, &|k, p| program(&dir.0, &name(k), p, file));
        made.into_iter().collect()
    };
    let mut time_h2h =
        |base: &PathBuf, cand: &PathBuf, margin: f64| compare_adaptive(base, cand, margin);
    let mut confirm_long = |_steps: &[Step],
                            cand: &PathBuf,
                            proof_seconds: f64,
                            pile: bool|
     -> Result<Verdict, String> {
        let mut v = Verdict {
            proof_seconds,
            pile,
            ..Verdict::default()
        };
        match compare(&before, cand, LONG) {
            Err(e) if broken(&e, pile) => return Err(e),
            Err(e) => v.note = Some(e),
            Ok(timing) => {
                v.timing = timing;
                if v.timing.is_none() {
                    v.note = Some(TOO_SHORT.to_string());
                }
            }
        }
        Ok(v)
    };
    search_core(
        plain,
        before.clone(),
        cfg,
        &mut prove_batch,
        &mut time_h2h,
        &mut confirm_long,
        tell,
    )
}

/// A deduplicated single-step candidate expansion ready for proof/timing.
type Candidate = (Node, Step, Vec<Step>, Module);

/// Gather deduplicated single-step candidate expansions across `beam`, capped by `max_tries`.
/// Refused rewrites are reported to `tell` so records name the missing rewrite.
fn collect_candidates(
    plain: &Program,
    beam: &[Node],
    visited: &mut HashSet<String>,
    tries_used: &mut usize,
    max_tries: usize,
    tell: &mut Tell,
) -> Result<Vec<Candidate>, String> {
    let mut pending = Vec::new();
    for parent in beam {
        for step in legal_moves(&parent.module) {
            if *tries_used + pending.len() >= max_tries {
                return Ok(pending);
            }
            let mut steps = parent.steps.clone();
            steps.push(step.clone());
            match apply(&plain.module, &steps) {
                Ok((child_mod, _)) => {
                    if !visited.insert(child_mod.dump()) {
                        continue;
                    }
                    pending.push((parent.clone(), step, steps, child_mod));
                }
                Err(reason) => {
                    *tries_used += 1;
                    let verdict = Verdict {
                        refused: Some(reason),
                        ..Verdict::default()
                    };
                    tell(&steps, &verdict)?;
                }
            }
        }
    }
    Ok(pending)
}

/// Select the next beam: up to `enabler_slots` structural enablers (capped at
/// `beam / 2` when winners exist so `--beam 1`/`--beam 2` never starve winners)
/// plus top winners.
fn select_next_beam(
    cfg: SearchConfig,
    mut next_winners: Vec<Node>,
    mut next_enablers: Vec<Node>,
) -> Vec<Node> {
    next_enablers.sort_by(|a, b| b.est_ratio.total_cmp(&a.est_ratio));
    next_winners.sort_by(|a, b| b.est_low.total_cmp(&a.est_low));

    let max_enablers = if next_winners.is_empty() {
        cfg.enabler_slots.min(cfg.beam)
    } else {
        cfg.enabler_slots.min(cfg.beam / 2)
    };
    let enablers_take = max_enablers.min(next_enablers.len());
    let winners_take = (cfg.beam - enablers_take).min(next_winners.len());
    let mut next_beam = Vec::with_capacity(winners_take + enablers_take);
    next_beam.extend(next_winners.into_iter().take(winners_take));
    next_beam.extend(next_enablers.into_iter().take(enablers_take));
    next_beam
}

/// Whether a confirmed finalist `(steps_len, t)` beats `chosen` by `LONG.low`,
/// preferring shorter recipes then higher `ratio` on ties.
fn is_better_finalist(
    chosen: &Option<(Vec<Step>, Verdict, f64, f64)>,
    steps_len: usize,
    t: Timing,
) -> bool {
    let Some((best_steps, _, best_low, best_ratio)) = chosen else {
        return true;
    };
    t.low > *best_low
        || (t.low == *best_low && steps_len < best_steps.len())
        || (t.low == *best_low && steps_len == best_steps.len() && t.ratio > *best_ratio)
}

/// Confirm top-K finalists directly against `plain` with `LONG` and select
/// the finalist with the highest conservative `LONG.low` (> 1.0 + cfg.margin).
fn confirm_finalists<FConfirm>(
    cfg: SearchConfig,
    mut finalists_pool: Vec<Node>,
    confirm_long: &mut FConfirm,
) -> Result<(Vec<Step>, Verdict), String>
where
    FConfirm: FnMut(&[Step], &PathBuf, f64, bool) -> Result<Verdict, String>,
{
    if finalists_pool.is_empty() {
        return Ok((Vec::new(), Verdict::default()));
    }
    finalists_pool.sort_by(|a, b| {
        b.est_low
            .total_cmp(&a.est_low)
            .then_with(|| a.steps.len().cmp(&b.steps.len()))
    });
    let mut chosen: Option<(Vec<Step>, Verdict, f64, f64)> = None;
    for cand in finalists_pool.into_iter().take(cfg.finalists) {
        let verdict = confirm_long(&cand.steps, &cand.made, cand.proof_seconds, cand.pile)?;
        if verdict.refused.is_some() {
            continue;
        }
        let Some(t) = verdict.timing else {
            continue;
        };
        if t.low.partial_cmp(&(1.0 + cfg.margin)) != Some(std::cmp::Ordering::Greater) {
            continue;
        }
        if is_better_finalist(&chosen, cand.steps.len(), t) {
            chosen = Some((cand.steps, verdict, t.low, t.ratio));
        }
    }
    match chosen {
        Some((steps, verdict, _, _)) => Ok((steps, verdict)),
        None => Ok((Vec::new(), Verdict::default())),
    }
}

/// Whether a structural step unlocks or preserves follow-up optimization moves.
fn unlocks_followup(
    step: &Step,
    parent: &Node,
    child_mod: &Module,
    nests_count: usize,
    pairs_count: usize,
) -> bool {
    match step.what {
        What::Inline(_) => {
            nests_count > parent.nests_count
                || pairs_count > parent.pairs_count
                || !calls(child_mod).is_empty()
        }
        What::Fuse(_, _) => pairs_count > 0 || nests_count > 0,
        What::Jam(_, _) => false,
    }
}

/// Time one proved candidate directly against `before` (`plain`), report to
/// `tell`, and classify it as `Some((node, true))` for a CI winner,
/// `Some((node, false))` for a structural enabler, or `None` if pruned.
#[allow(clippy::too_many_arguments)]
fn classify_candidate<FTime>(
    before: &PathBuf,
    parent: &Node,
    step: &Step,
    steps: &[Step],
    child_mod: &Module,
    mut verdict: Verdict,
    fast: Option<PathBuf>,
    cfg: SearchConfig,
    time_h2h: &mut FTime,
    tell: &mut Tell,
) -> Result<Option<(Node, bool)>, String>
where
    FTime: FnMut(&PathBuf, &PathBuf, f64) -> Result<Option<Timing>, String>,
{
    let parent_won = parent.est_low > 1.0 + cfg.margin;
    let gate = if parent_won {
        parent.est_low * (1.0 + cfg.margin)
    } else {
        1.0 + cfg.margin
    };
    let req_margin = (gate - 1.0).max(cfg.margin);
    if let Some(fast_path) = &fast {
        match time_h2h(before, fast_path, req_margin) {
            Err(e) if broken(&e, verdict.pile) => return Err(e),
            Err(e) => verdict.note = Some(e),
            Ok(timing) => {
                verdict.timing = timing;
                if verdict.timing.is_none() {
                    verdict.note = Some(TOO_SHORT.to_string());
                }
            }
        }
    }
    tell(steps, &verdict)?;

    let (Some(made), Some(t)) = (fast, verdict.timing) else {
        return Ok(None);
    };
    let nests_count = unjammed_nests(child_mod).len();
    let pairs_count = pairs(child_mod).len();
    let unlocked = unlocks_followup(step, parent, child_mod, nests_count, pairs_count);

    let is_winner = t.low > gate;
    let is_enabler =
        !is_winner && is_structural_step(step) && t.high >= cfg.enabler_high_floor && unlocked;
    if !is_winner && !is_enabler {
        return Ok(None);
    }
    let node = Node {
        steps: steps.to_vec(),
        module: child_mod.clone(),
        made,
        proof_seconds: verdict.proof_seconds,
        pile: verdict.pile,
        est_ratio: t.ratio,
        est_low: t.low,
        nests_count,
        pairs_count,
    };
    Ok(Some((node, is_winner)))
}

/// Evaluate all pending candidates at one beam depth in batches of `AT_ONCE`.
#[allow(clippy::too_many_arguments)]
fn expand_depth<FProve, FTime>(
    before: &PathBuf,
    pending: &[Candidate],
    cfg: SearchConfig,
    started: Instant,
    max_wall: Duration,
    tries_used: &mut usize,
    prove_batch: &mut FProve,
    time_h2h: &mut FTime,
    tell: &mut Tell,
) -> Result<(Vec<Node>, Vec<Node>), String>
where
    FProve: FnMut(&[Vec<Step>]) -> Result<Vec<(Verdict, Option<PathBuf>)>, String>,
    FTime: FnMut(&PathBuf, &PathBuf, f64) -> Result<Option<Timing>, String>,
{
    let mut next_winners = Vec::new();
    let mut next_enablers = Vec::new();

    for chunk in pending.chunks(AT_ONCE) {
        if started.elapsed() >= max_wall {
            break;
        }
        let step_lists: Vec<Vec<Step>> = chunk.iter().map(|(_, _, s, _)| s.clone()).collect();
        *tries_used += step_lists.len();
        let proved = prove_batch(&step_lists)?;

        for ((parent, step, steps, child_mod), (verdict, fast)) in chunk.iter().zip(proved) {
            if let Some((node, is_winner)) = classify_candidate(
                before, parent, step, steps, child_mod, verdict, fast, cfg, time_h2h, tell,
            )? {
                if is_winner {
                    next_winners.push(node);
                } else {
                    next_enablers.push(node);
                }
            }
        }
    }
    Ok((next_winners, next_enablers))
}

/// Deterministic core beam search, parameterized by prove/build and timing
/// hooks for fast, reproducible unit testing.
fn search_core<FProve, FTime, FConfirm>(
    plain: &Program,
    before: PathBuf,
    cfg: SearchConfig,
    prove_batch: &mut FProve,
    time_h2h: &mut FTime,
    confirm_long: &mut FConfirm,
    tell: &mut Tell,
) -> Result<(Vec<Step>, Verdict), String>
where
    FProve: FnMut(&[Vec<Step>]) -> Result<Vec<(Verdict, Option<PathBuf>)>, String>,
    FTime: FnMut(&PathBuf, &PathBuf, f64) -> Result<Option<Timing>, String>,
    FConfirm: FnMut(&[Step], &PathBuf, f64, bool) -> Result<Verdict, String>,
{
    let started = Instant::now();
    let max_wall = Duration::from_secs(cfg.max_seconds);
    let mut visited = HashSet::new();
    visited.insert(plain.module.dump());

    let root = Node {
        steps: Vec::new(),
        module: plain.module.clone(),
        made: before.clone(),
        proof_seconds: 0.0,
        pile: false,
        est_ratio: 1.0,
        est_low: 1.0,
        nests_count: unjammed_nests(&plain.module).len(),
        pairs_count: pairs(&plain.module).len(),
    };
    let mut beam = vec![root];
    let mut finalists_pool: Vec<Node> = Vec::new();
    let mut tries_used = 0usize;

    for _depth in 0..cfg.max_depth {
        if beam.is_empty() || tries_used >= cfg.max_tries || started.elapsed() >= max_wall {
            break;
        }
        let pending = collect_candidates(
            plain,
            &beam,
            &mut visited,
            &mut tries_used,
            cfg.max_tries,
            tell,
        )?;
        if pending.is_empty() {
            break;
        }
        let (next_winners, next_enablers) = expand_depth(
            &before,
            &pending,
            cfg,
            started,
            max_wall,
            &mut tries_used,
            prove_batch,
            time_h2h,
            tell,
        )?;
        finalists_pool.extend(next_winners.iter().cloned());
        beam = select_next_beam(cfg, next_winners, next_enablers);
    }

    confirm_finalists(cfg, finalists_pool, confirm_long)
}

type Made = Result<(Verdict, Option<PathBuf>), String>;

/// The versions of `tries`, proven and built, at the same time.
fn all(
    plain: &Program,
    tries: &[Vec<Step>],
    build: &(dyn Fn(usize, &Program) -> Result<PathBuf, String> + Sync),
) -> Vec<Made> {
    let one = |k: usize, steps: &[Step]| -> Made {
        let (verdict, fast) = version(plain, steps)?;
        let fast = fast.map(|p| build(k, &p)).transpose()?;
        Ok((verdict, fast))
    };
    std::thread::scope(|s| {
        let one = &one;
        let each = tries.iter().enumerate();
        let each: Vec<_> = each
            .map(|(k, steps)| s.spawn(move || one(k, steps)))
            .collect();
        let ended = || Err("a thread ended".to_string());
        each.into_iter()
            .map(|t| t.join().unwrap_or_else(|_| ended()))
            .collect()
    })
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
