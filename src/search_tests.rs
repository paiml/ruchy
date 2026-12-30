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

fn score_escalated_child(b: &std::path::Path, req_margin: f64, saw: &mut bool) -> Timing {
    let s = b.to_string_lossy();
    let trimmed = s.trim_end_matches(';');
    if trimmed == "jam f 0 4" {
        return timing(1.40, 1.30, 1.50);
    }
    let is_child = trimmed.starts_with("jam f 0 4;jam f ");
    if is_child && (trimmed.ends_with(" 2") || trimmed.ends_with(" 4")) {
        assert!(
            (req_margin - (1.30 * 1.02 - 1.0)).abs() < 1e-9,
            "req_margin={req_margin}"
        );
        *saw = true;
        return if trimmed.ends_with(" 2") {
            timing(1.38, 1.31, 1.45)
        } else {
            timing(1.60, 1.50, 1.70)
        };
    }
    timing(1.00, 0.96, 1.04)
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
        Ok(Some(score_escalated_child(
            b,
            req_margin,
            &mut saw_escalated_margin,
        )))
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

const THREE_LOOP_FUSE_SRC: &str = "\
def f (n : Nat) : Nat :=
  let mut a : Nat := 0
  let mut b : Nat := 0
  let mut c : Nat := 0
  for i in 0..n do
    a := a + i
  for j in 0..n do
    b := b + j
  for k in 0..n do
    c := c + k
  a + b + c
def main : Nat := f 4
";

const TWO_NEST_INNER_FUSE_SRC: &str = "\
def f (n : Nat) (m : Nat) (k : Nat) : Nat :=
  let mut a : Nat := 0
  let mut b : Nat := 0
  for i in 0..n do
    for j in 0..m do
      a := a + i + j
  for p in 0..n do
    for q in 0..k do
      b := b + p + q
  a + b
def main : Nat := f 4 4 4
";

const TWO_NEST_FUSE_JAM_SRC: &str = "\
def f (n : Nat) : Nat :=
  let mut a : Nat := 0
  let mut b : Nat := 0
  for i in 0..n do
    let mut t : Nat := 0
    for j in 0..n do
      t := t + i + j
    a := a + t
  for p in 0..n do
    b := b + p
  a + b
def main : Nat := f 4
";

fn run_fuse_enabler_case(src: &str, win_tag: &str, win_timing: Timing) -> (Vec<Step>, Verdict) {
    let plain = parse_program(src);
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
    let mut time = |_a: &PathBuf, b: &PathBuf, _m: f64| {
        let tag = b.to_string_lossy();
        let t = if tag.trim_end_matches(';') == win_tag {
            win_timing
        } else {
            timing(1.00, 0.97, 1.03)
        };
        Ok(Some(t))
    };
    let mut confirm = |_steps: &[Step], _p: &PathBuf, _ps: f64, _pile: bool| {
        Ok(Verdict {
            timing: Some(win_timing),
            ..Verdict::default()
        })
    };
    let mut tell = |_s: &[Step], _v: &Verdict| Ok(());
    search_core(
        &plain,
        PathBuf::from("plain"),
        cfg,
        &mut prove,
        &mut time,
        &mut confirm,
        &mut tell,
    )
    .expect("search")
}

#[test]
fn fuse_enabler_retains_chained_three_loop_fusion() {
    let (steps, verdict) = run_fuse_enabler_case(
        THREE_LOOP_FUSE_SRC,
        "fuse f 0 1;fuse f 0 1",
        timing(1.40, 1.25, 1.55),
    );
    assert_eq!(
        crate::recipe::text(&steps),
        "fuse f 0 1\nfuse f 0 1\n",
        "neutral first fuse must survive as enabler for chained second fuse"
    );
    assert_eq!(verdict.timing.expect("t").low, 1.25);
}

#[test]
fn fuse_enabler_retains_2d_outer_fuse_for_inner_fuse() {
    let (steps, verdict) = run_fuse_enabler_case(
        TWO_NEST_INNER_FUSE_SRC,
        "fuse f 0 2;fuse f 1 2",
        timing(1.45, 1.30, 1.60),
    );
    assert_eq!(
        crate::recipe::text(&steps),
        "fuse f 0 2\nfuse f 1 2\n",
        "neutral outer fuse must survive as enabler for newly adjacent inner fuse"
    );
    assert_eq!(verdict.timing.expect("t").low, 1.30);
}

#[test]
fn fuse_enabler_retains_outer_fuse_for_followup_jam() {
    let (steps, verdict) = run_fuse_enabler_case(
        TWO_NEST_FUSE_JAM_SRC,
        "fuse f 0 2;jam f 0 4",
        timing(1.50, 1.35, 1.65),
    );
    assert_eq!(
        crate::recipe::text(&steps),
        "fuse f 0 2\njam f 0 4\n",
        "neutral outer fuse must survive as enabler for follow-up jam"
    );
    assert_eq!(verdict.timing.expect("t").low, 1.35);
}
