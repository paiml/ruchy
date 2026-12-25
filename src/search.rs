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

/// Legal single-step moves from `module`: individual `inline`, individual
/// `fuse`, and `jam` on unjammed loop nests (innermost-first), structurally
/// skipping already-jammed outer loops and generated scalar tail loops.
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
            let step = Step {
                func: func.clone(),
                what: What::Jam(which, turns),
            };
            if apply(module, std::slice::from_ref(&step)).is_ok() {
                out.push(step);
            }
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

/// Gather deduplicated single-step candidate expansions across `beam`, capped by `max_tries`.
fn collect_candidates(
    plain: &Program,
    beam: &[Node],
    visited: &mut HashSet<String>,
    tries_used: usize,
    max_tries: usize,
) -> Vec<(Node, Step, Vec<Step>, Module)> {
    let mut pending = Vec::new();
    for parent in beam {
        for step in legal_moves(&parent.module) {
            if tries_used + pending.len() >= max_tries {
                return pending;
            }
            let mut steps = parent.steps.clone();
            steps.push(step.clone());
            let Ok((child_mod, _)) = apply(&plain.module, &steps) else {
                continue;
            };
            if !visited.insert(child_mod.dump()) {
                continue;
            }
            pending.push((parent.clone(), step, steps, child_mod));
        }
    }
    pending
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
    let unlocked = nests_count > parent.nests_count
        || pairs_count > parent.pairs_count
        || (matches!(step.what, What::Inline(_)) && !calls(child_mod).is_empty());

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
    pending: &[(Node, Step, Vec<Step>, Module)],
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
        let pending = collect_candidates(plain, &beam, &mut visited, tries_used, cfg.max_tries);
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
mod tests {
    use super::{broken, search_core, SearchConfig, DIFFER, FAULT};
    use crate::clock::Timing;
    use crate::judge::{Program, Verdict};
    use crate::recipe::Step;
    use std::path::PathBuf;

    fn parse_program(src: &str) -> Program {
        let ast = crate::parse::parse(src).expect("parse");
        let typed = crate::check::check(&ast).expect("check");
        let module = crate::lower::lower(&typed);
        module.verify().expect("verify");
        Program {
            module,
            fell: Vec::new(),
        }
    }

    fn timing(ratio: f64, low: f64, high: f64) -> Timing {
        Timing {
            ratio,
            low,
            high,
            pairs: 13,
            before: 0.05,
        }
    }

    const NESTED_SRC: &str = "\
def f (n : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..n do
    let mut t : Nat := 0
    for j in 0..n do
      t := t + i + j
    s := s + t
  s
def main : Nat := f 10
";

    const COMPOUND_SRC: &str = "\
def helper (x : Nat) (n : Nat) : Nat :=
  let mut s : Nat := 0
  for j in 0..n do
    s := s + x + j
  s
def f (n : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..n do
    s := s + helper i n
  s
def main : Nat := f 10
";

    #[test]
    fn what_ends_a_search() {
        let differ = format!("{DIFFER}: 1 and 2");
        assert!(broken(&differ, false) && broken(&differ, true));
        assert!(broken(FAULT, false) && !broken(FAULT, true));
        assert!(!broken("the program took more than 60s", false));
    }

    #[test]
    fn noise_with_high_point_estimate_but_low_ci_is_rejected() {
        let plain = parse_program(NESTED_SRC);
        let cfg = SearchConfig {
            max_depth: 1,
            max_tries: 8,
            ..SearchConfig::default()
        };
        let mut proved_count = 0usize;
        let mut prove = |batch: &[Vec<Step>]| {
            proved_count += batch.len();
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        // Point estimate looks 1.08x faster, but 95% CI straddles 1.0 (0.94..1.22).
        let mut time = |_a: &PathBuf, _b: &PathBuf, _m: f64| Ok(Some(timing(1.08, 0.94, 1.22)));
        let mut confirm =
            |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| -> Result<Verdict, String> {
                panic!("noisy candidate should never reach LONG confirmation")
            };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, _) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert!(proved_count >= 1, "anti-vacuity: must evaluate candidates");
        assert!(steps.is_empty(), "noisy step must be rejected: {steps:?}");
    }

    #[test]
    fn compound_two_step_win_survives_neutral_enabler() {
        let plain = parse_program(COMPOUND_SRC);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 2,
            max_tries: 16,
            ..SearchConfig::default()
        };
        let mut prove = |batch: &[Vec<Step>]| {
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        // Depth 1 `inline f helper` is neutral (0.99x [0.94..1.04]),
        // Depth 2 `inline f helper; jam f 0 8` is 2.10x [1.95..2.25] directly vs plain.
        let mut time = |a: &PathBuf, b: &PathBuf, _m: f64| {
            assert_eq!(a, &PathBuf::from("plain"), "must time directly vs plain");
            let s = b.to_string_lossy();
            if s.contains("jam f 0 8") {
                Ok(Some(timing(2.10, 1.95, 2.25)))
            } else if s.contains("inline f helper") && !s.contains("jam") {
                Ok(Some(timing(0.99, 0.94, 1.04)))
            } else {
                Ok(Some(timing(1.00, 0.96, 1.04)))
            }
        };
        let mut confirm = |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            Ok(Verdict {
                timing: Some(timing(2.08, 1.92, 2.20)),
                ..Verdict::default()
            })
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, verdict) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert_eq!(steps.len(), 2, "expected 2-step compound win: {steps:?}");
        assert_eq!(verdict.word(), "faster");
    }

    #[test]
    fn finalist_selection_picks_highest_long_low_not_noisy_spike() {
        let plain = parse_program(NESTED_SRC);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 1,
            max_tries: 8,
            finalists: 3,
            ..SearchConfig::default()
        };
        let mut prove = |batch: &[Vec<Step>]| {
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        // Adaptive ranks `jam f 0 8` #1 (est_low=1.50) and `jam f 0 4` #2 (est_low=1.30).
        // LONG drops `jam f 0 8` to 1.10 while `jam f 0 4` holds 1.32 -> replacement branch runs.
        let mut time = |_a: &PathBuf, b: &PathBuf, _m: f64| {
            let s = b.to_string_lossy();
            if s.contains("jam f 0 8") {
                Ok(Some(timing(1.65, 1.50, 1.80)))
            } else if s.contains("jam f 0 4") {
                Ok(Some(timing(1.40, 1.30, 1.48)))
            } else {
                Ok(Some(timing(1.00, 0.95, 1.05)))
            }
        };
        let mut confirm = |steps: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            let s = crate::recipe::text(steps);
            let t = if s.contains("jam f 0 4") {
                timing(1.40, 1.32, 1.48)
            } else {
                timing(1.55, 1.10, 1.95)
            };
            Ok(Verdict {
                timing: Some(t),
                ..Verdict::default()
            })
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, verdict) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert_eq!(crate::recipe::text(&steps).trim(), "jam f 0 4");
        assert_eq!(verdict.timing.expect("t").low, 1.32);
    }

    #[test]
    fn budget_cap_limits_total_tries() {
        let plain = parse_program(NESTED_SRC);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 3,
            max_tries: 2,
            ..SearchConfig::default()
        };
        let mut proved_count = 0usize;
        let mut prove = |batch: &[Vec<Step>]| {
            proved_count += batch.len();
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        let mut time = |_a: &PathBuf, _b: &PathBuf, _m: f64| Ok(Some(timing(1.20, 1.10, 1.30)));
        let mut confirm = |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            Ok(Verdict {
                timing: Some(timing(1.20, 1.10, 1.30)),
                ..Verdict::default()
            })
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let _ = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert_eq!(proved_count, 2);
    }

    #[test]
    fn dedup_prevents_redundant_evaluations() {
        // Two independent helper calls in f: inlining a then b vs b then a
        // yields identical IR, so visited-set dedup evaluates the combined IR once.
        let src = "\
def g (x : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..x do
    s := s + i
  s
def h (x : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..x do
    s := s + i
  s
def f (n : Nat) : Nat := g n + h n
def main : Nat := f 10
";
        let plain = parse_program(src);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 2,
            max_tries: 32,
            ..SearchConfig::default()
        };
        let mut seen_dumps = std::collections::HashSet::new();
        let mut prove = |batch: &[Vec<Step>]| {
            for steps in batch {
                let (m, _) = crate::recipe::apply(&plain.module, steps).expect("apply");
                assert!(
                    seen_dumps.insert(m.dump()),
                    "duplicate IR evaluated for {steps:?}"
                );
            }
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        let mut time = |_a: &PathBuf, _b: &PathBuf, _m: f64| Ok(Some(timing(1.10, 1.05, 1.15)));
        let mut confirm = |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            Ok(Verdict {
                timing: Some(timing(1.10, 1.05, 1.15)),
                ..Verdict::default()
            })
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let _ = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert!(seen_dumps.len() >= 3);
    }

    #[test]
    fn no_rejam_after_jam_limits_nested_src_to_four_tries() {
        let plain = parse_program(NESTED_SRC);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 4,
            max_tries: 48,
            ..SearchConfig::default()
        };
        let mut proved_count = 0usize;
        let mut prove = |batch: &[Vec<Step>]| {
            proved_count += batch.len();
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        let mut time = |_a: &PathBuf, _b: &PathBuf, _m: f64| Ok(Some(timing(1.40, 1.25, 1.55)));
        let mut confirm = |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            Ok(Verdict {
                timing: Some(timing(1.40, 1.25, 1.55)),
                ..Verdict::default()
            })
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, _) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert_eq!(proved_count, 4, "jammed function must not be re-jammed");
        assert_eq!(steps.len(), 1);
    }

    #[test]
    fn beam_one_and_two_do_not_starve_winners() {
        let plain = parse_program(NESTED_SRC);
        let mk_node = |est_low: f64, est_ratio: f64| super::Node {
            steps: Vec::new(),
            module: plain.module.clone(),
            made: PathBuf::from("n"),
            proof_seconds: 0.1,
            pile: false,
            est_ratio,
            est_low,
            nests_count: 1,
            pairs_count: 0,
        };
        let winners = vec![mk_node(1.50, 1.60), mk_node(1.20, 1.30)];
        let enablers = vec![mk_node(0.95, 1.00), mk_node(0.92, 0.99)];

        let b1 = super::select_next_beam(
            SearchConfig {
                beam: 1,
                enabler_slots: 2,
                ..SearchConfig::default()
            },
            winners.clone(),
            enablers.clone(),
        );
        assert_eq!(b1.len(), 1);
        assert_eq!(b1[0].est_low, 1.50, "beam=1 must keep top winner");

        let b2 = super::select_next_beam(
            SearchConfig {
                beam: 2,
                enabler_slots: 2,
                ..SearchConfig::default()
            },
            winners,
            enablers,
        );
        assert_eq!(b2.len(), 2);
        assert_eq!(b2[0].est_low, 1.50, "beam=2 must keep top winner");
        assert_eq!(
            b2[1].est_ratio, 1.00,
            "beam=2 keeps 1 enabler alongside winner"
        );
    }

    #[test]
    fn confirm_finalists_skips_non_broken_error_and_respects_long_rejection() {
        let plain = parse_program(NESTED_SRC);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 1,
            max_tries: 8,
            finalists: 3,
            ..SearchConfig::default()
        };
        let mut prove = |batch: &[Vec<Step>]| {
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        let mut time = |_a: &PathBuf, b: &PathBuf, _m: f64| {
            let s = b.to_string_lossy();
            if s.contains("jam f 0 8") {
                Ok(Some(timing(1.60, 1.50, 1.70)))
            } else if s.contains("jam f 0 4") {
                Ok(Some(timing(1.35, 1.25, 1.45)))
            } else {
                Ok(Some(timing(1.00, 0.95, 1.05)))
            }
        };
        // Finalist #1 (`jam f 0 8`) hits non-broken timeout (note set, timing None);
        // finalist #2 (`jam f 0 4`) succeeds and must be selected.
        let mut confirm = |steps: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            let s = crate::recipe::text(steps);
            if s.contains("jam f 0 8") {
                Ok(Verdict {
                    note: Some("the program took more than 60s".to_string()),
                    ..Verdict::default()
                })
            } else {
                Ok(Verdict {
                    timing: Some(timing(1.35, 1.25, 1.45)),
                    ..Verdict::default()
                })
            }
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, verdict) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert_eq!(crate::recipe::text(&steps).trim(), "jam f 0 4");
        assert_eq!(verdict.timing.expect("t").low, 1.25);

        // When LONG rejects all finalists (low <= 1.0 + margin), return empty recipe.
        let mut confirm_reject = |_steps: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            Ok(Verdict {
                timing: Some(timing(1.05, 1.01, 1.09)),
                ..Verdict::default()
            })
        };
        let (steps2, _) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm_reject,
            &mut tell,
        )
        .expect("search");
        assert!(steps2.is_empty(), "LONG rejection must return empty recipe");
    }

    #[test]
    fn finalist_tie_breaking_prefers_shorter_then_higher_ratio() {
        assert!(super::is_better_finalist(
            &None,
            2,
            timing(1.30, 1.20, 1.40)
        ));
        let dummy_step = Step {
            func: "f".to_string(),
            what: crate::recipe::What::Jam(0, 4),
        };
        let chosen = Some((
            vec![dummy_step.clone(), dummy_step],
            Verdict::default(),
            1.20,
            1.30,
        ));
        // Shorter recipe with same low wins even with lower ratio:
        assert!(super::is_better_finalist(
            &chosen,
            1,
            timing(1.25, 1.20, 1.35)
        ));
        // Same low and same length: higher ratio wins, lower ratio loses:
        assert!(super::is_better_finalist(
            &chosen,
            2,
            timing(1.35, 1.20, 1.45)
        ));
        assert!(!super::is_better_finalist(
            &chosen,
            2,
            timing(1.25, 1.20, 1.35)
        ));
    }

    #[test]
    fn regressing_enabler_is_pruned_and_plain_relative_timing_prevents_false_win() {
        let plain = parse_program(COMPOUND_SRC);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 2,
            max_tries: 16,
            ..SearchConfig::default()
        };
        let mut proved = Vec::new();
        let mut prove = |batch: &[Vec<Step>]| {
            for s in batch {
                proved.push(crate::recipe::text(s));
            }
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        // `inline f helper` regresses (high=0.90 < 0.95) -> must be pruned at depth 0.
        let mut time = |_a: &PathBuf, _b: &PathBuf, _m: f64| Ok(Some(timing(0.85, 0.80, 0.90)));
        let mut confirm =
            |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| -> Result<Verdict, String> {
                panic!("regressing enabler must never produce finalists")
            };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, _) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert!(steps.is_empty());
        assert!(
            !proved.is_empty(),
            "anti-vacuity: must evaluate depth-1 enabler"
        );
        assert!(
            proved.iter().all(|s| !s.contains("jam")),
            "pruned regressing enabler must not expand to depth 2: {proved:?}"
        );

        // Subcase 2: surviving slightly-slow enabler (0.90x, high=0.96 >= 0.95)
        // expands depth-2 `inline f helper; jam ...`, which beats parent (1.00/0.90 = 1.11x)
        // yet is NOT faster than plain (1.00x [0.96..1.04]) -> must be rejected.
        let mut proved2 = Vec::new();
        let mut prove2 = |batch: &[Vec<Step>]| {
            for s in batch {
                proved2.push(crate::recipe::text(s));
            }
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        let mut time2 = |a: &PathBuf, b: &PathBuf, _m: f64| {
            assert_eq!(a, &PathBuf::from("plain"));
            let s = b.to_string_lossy();
            if s.contains("jam") {
                Ok(Some(timing(1.00, 0.96, 1.04)))
            } else {
                Ok(Some(timing(0.90, 0.85, 0.96)))
            }
        };
        let mut confirm2 =
            |_s: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| -> Result<Verdict, String> {
                panic!("plain-relative non-winner must never reach LONG confirmation")
            };
        let (steps2, _) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove2,
            &mut time2,
            &mut confirm2,
            &mut tell,
        )
        .expect("search");
        assert!(
            proved2.iter().any(|s| s.contains("jam")),
            "surviving enabler must expand to depth 2: {proved2:?}"
        );
        assert!(steps2.is_empty(), "false win vs plain must be rejected");
    }

    #[test]
    fn parent_won_escalates_margin_and_rejects_non_improving_child() {
        let src_sib = "\
def f (n : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..n do
    let mut t : Nat := 0
    for j in 0..n do
      t := t + i + j
    s := s + t
  for a in 0..n do
    let mut u : Nat := 0
    for b in 0..n do
      u := u + a + b
    s := s + u
  s
def main : Nat := f 4
";
        let plain = parse_program(src_sib);
        let cfg = SearchConfig {
            beam: 4,
            max_depth: 2,
            max_tries: 32,
            ..SearchConfig::default()
        };
        let mut prove = |batch: &[Vec<Step>]| {
            Ok(batch
                .iter()
                .map(|s| {
                    let tag = crate::recipe::text(s).replace('\n', ";");
                    (Verdict::default(), Some(PathBuf::from(tag)))
                })
                .collect())
        };
        // Depth 0 `jam f 0 4` wins with low=1.30 -> gate = 1.30 * 1.02 = 1.326,
        // so depth 1 `jam f 0 4; jam f <second> ...` must receive req_margin = 0.326.
        // turns=2 scores low=1.31 (<= 1.326, rejected); turns=4 scores low=1.50 (wins).
        let mut saw_escalated_margin = false;
        let mut confirmed_recipes = Vec::new();
        let mut time = |_a: &PathBuf, b: &PathBuf, req_margin: f64| {
            let s = b.to_string_lossy();
            let trimmed = s.trim_end_matches(';');
            if trimmed == "jam f 0 4" {
                Ok(Some(timing(1.40, 1.30, 1.50)))
            } else if trimmed.starts_with("jam f 0 4;jam f ") && trimmed.ends_with(" 2") {
                assert!(
                    (req_margin - (1.30 * 1.02 - 1.0)).abs() < 1e-9,
                    "req_margin={req_margin}"
                );
                saw_escalated_margin = true;
                Ok(Some(timing(1.38, 1.31, 1.45)))
            } else if trimmed.starts_with("jam f 0 4;jam f ") && trimmed.ends_with(" 4") {
                assert!(
                    (req_margin - (1.30 * 1.02 - 1.0)).abs() < 1e-9,
                    "req_margin={req_margin}"
                );
                saw_escalated_margin = true;
                Ok(Some(timing(1.60, 1.50, 1.70)))
            } else {
                Ok(Some(timing(1.00, 0.96, 1.04)))
            }
        };
        let mut confirm = |steps: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
            let txt = crate::recipe::text(steps);
            confirmed_recipes.push(txt.clone());
            let t = if steps.len() == 2 {
                timing(1.60, 1.50, 1.70)
            } else {
                timing(1.40, 1.30, 1.50)
            };
            Ok(Verdict {
                timing: Some(t),
                ..Verdict::default()
            })
        };
        let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
        let (steps, verdict) = search_core(
            &plain,
            PathBuf::from("plain"),
            cfg,
            &mut prove,
            &mut time,
            &mut confirm,
            &mut tell,
        )
        .expect("search");
        assert!(
            saw_escalated_margin,
            "depth-2 child must receive escalated req_margin"
        );
        assert!(
            confirmed_recipes
                .iter()
                .all(|r| !(r.lines().count() == 2 && r.trim_end().ends_with(" 2"))),
            "non-improving child (1.31 <= 1.326) must not enter finalists: {confirmed_recipes:?}"
        );
        assert_eq!(
            steps.len(),
            2,
            "improving 2-step multi-jam winner should be chosen: {steps:?}"
        );
        assert_eq!(verdict.timing.expect("t").low, 1.50);
    }

    #[test]
    fn structural_jam_filter_blocks_rejam_tail_and_cross_fn_but_allows_2d_and_sibling() {
        use crate::recipe::{apply, What};
        use crate::rewrite::unjammed_nests;

        // (a) 2-deep nest after jam -> 0 unjammed nests.
        let p2 = parse_program(NESTED_SRC);
        let s_jam = Step {
            func: "f".to_string(),
            what: What::Jam(0, 4),
        };
        let (m2, _) = apply(&p2.module, &[s_jam]).expect("jam 2d");
        assert!(
            unjammed_nests(&m2).is_empty(),
            "jammed 2-deep nest must have 0 unjammed nests"
        );

        // (b) 3-deep nest after jam f 0 4 -> inner nest (loop 1) kept, tail's inner nest skipped.
        let src_3d = "\
def f (n : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..n do
    let mut u : Nat := 0
    for j in 0..n do
      let mut t : Nat := 0
      for h in 0..n do
        t := t + i + j + h
      u := u + t
    s := s + u
  s
def main : Nat := f 4
";
        let p3 = parse_program(src_3d);
        let (m3, _) = apply(
            &p3.module,
            &[Step {
                func: "f".to_string(),
                what: What::Jam(0, 4),
            }],
        )
        .expect("jam 3d");
        assert_eq!(
            unjammed_nests(&m3),
            vec![("f".to_string(), 1)],
            "only inner nest inside jammed body is eligible (tail's inner nest skipped)"
        );

        // (c) Two sibling nests: after jamming first, second nest remains eligible.
        let src_sib = "\
def f (n : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..n do
    let mut t : Nat := 0
    for j in 0..n do
      t := t + i + j
    s := s + t
  for a in 0..n do
    let mut u : Nat := 0
    for b in 0..n do
      u := u + a + b
    s := s + u
  s
def main : Nat := f 4
";
        let ps = parse_program(src_sib);
        let (ms, _) = apply(
            &ps.module,
            &[Step {
                func: "f".to_string(),
                what: What::Jam(0, 4),
            }],
        )
        .expect("jam sibling");
        assert_eq!(
            unjammed_nests(&ms).len(),
            1,
            "second independent sibling nest must stay eligible"
        );

        // (d) Cross-function `jam g 0 4; inline f g` -> 0 unjammed nests in f.
        let src_cross = "\
def g (n : Nat) : Nat :=
  let mut s : Nat := 0
  for i in 0..n do
    let mut t : Nat := 0
    for j in 0..n do
      t := t + i + j
    s := s + t
  s
def f (n : Nat) : Nat := g n
def main : Nat := f 4
";
        let pc = parse_program(src_cross);
        let (mc, _) = apply(
            &pc.module,
            &[
                Step {
                    func: "g".to_string(),
                    what: What::Jam(0, 4),
                },
                Step {
                    func: "f".to_string(),
                    what: What::Inline("g".to_string()),
                },
            ],
        )
        .expect("jam g then inline into f");
        assert!(
            unjammed_nests(&mc)
                .iter()
                .all(|(fn_name, _)| fn_name != "f"),
            "inlined jammed+tail loops in f must be filtered: {:?}",
            unjammed_nests(&mc)
        );
    }
}
