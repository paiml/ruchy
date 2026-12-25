//! Looking for the recipe that makes a program fastest. It starts from the
//! program as it is, from one with functions in place of their calls, and
//! from each of the two with loops as one. From each start every loop with a
//! loop inside is tried with several numbers of turns, on top of the steps
//! found so far and in place of them. Each version is proven and timed, and
//! a step is kept if it helps.

use crate::clock::{lasts, DIFFER, FAULT, LONG, QUICK, TOO_SHORT};
use crate::ir::Module;
use crate::judge::{program, version, Folder, Program, Verdict};
use crate::recipe::{apply, Step, What};
use crate::rewrite::{calls, nests, pairs};
use std::path::PathBuf;

/// The numbers of turns that are tried.
const TURNS: [u32; 4] = [2, 4, 8, 16];
/// A step has to make the program this much faster to be kept.
const GAIN: f64 = 1.05;
/// How many versions are proven and built at a time.
const AT_ONCE: usize = 3;
/// The most calls that become functions, and the most loops that become one
/// with another, before the first version is timed.
const MOST: usize = 12;

/// Hears what came of a try.
type Tell<'a> = dyn FnMut(&[Step], &Verdict) -> Result<(), String> + 'a;

/// A version, and how much faster it is.
#[derive(Clone)]
struct Best {
    steps: Vec<Step>,
    made: PathBuf,
    ratio: f64,
}

/// Whether what a proven version did cannot be, so that nothing here is to be
/// believed: it gives something else, or stops where the plain program does
/// not. With calls that `pile` up it may stop at the limit on them.
fn broken(what: &str, pile: bool) -> bool {
    what.starts_with(DIFFER) || what == FAULT && !pile
}

/// The best recipe, or none, and what came of it; `tell` hears of every try.
pub(crate) fn search(
    plain: &Program,
    file: &str,
    tell: &mut Tell,
) -> Result<(Vec<Step>, Verdict), String> {
    let starts = starts(&plain.module);
    if starts.len() == 1 && nests(&plain.module).is_empty() {
        return Ok(Default::default());
    }
    let dir = Folder::new()?;
    let before = program(&dir.0, "plain", plain, file)?;
    if !lasts(&before)? {
        let note = Some(TOO_SHORT.to_string());
        let verdict = Verdict::default();
        return Ok((Vec::new(), Verdict { note, ..verdict }));
    }
    let mut files = 0;
    // Those of `tries` that are right, and how much faster each is.
    let mut judge = |tries: &[Vec<Step>]| -> Result<Vec<Best>, String> {
        let mut right = Vec::new();
        for some in tries.chunks(AT_ONCE) {
            files += some.len();
            let name = |k: usize| format!("fast-{}", files - k);
            let made = all(plain, some, &|k, p| program(&dir.0, &name(k), p, file));
            for (steps, made) in some.iter().zip(made) {
                let (mut verdict, fast) = made?;
                if let Some(fast) = &fast {
                    match verdict.time(&before, fast, QUICK) {
                        Err(e) if broken(&e, verdict.pile) => return Err(e),
                        // One that fails is not the end of the search.
                        Err(e) => verdict.note = Some(e),
                        Ok(()) => {}
                    }
                }
                tell(steps, &verdict)?;
                if let (Some(made), Some(t)) = (fast, verdict.timing) {
                    let (steps, ratio) = (steps.clone(), t.ratio);
                    right.push(Best { steps, made, ratio });
                }
            }
        }
        Ok(right)
    };
    let mut best = Best {
        steps: Vec::new(),
        made: before.clone(),
        ratio: 1.0,
    };
    for start in starts {
        let mut here = match start.is_empty() {
            true => best.clone(),
            false => match judge(std::slice::from_ref(&start))?.pop() {
                Some(here) => here,
                None => continue,
            },
        };
        let module = apply(&plain.module, &start)?.0;
        // The last loop first: a step moves the numbers of later loops only.
        for (func, which) in nests(&module).into_iter().rev() {
            let with = |steps: &[Step], turns| {
                let (func, what) = (func.clone(), What::Jam(which, turns));
                let mut steps = steps.to_vec();
                steps.push(Step { func, what });
                steps
            };
            // On top of what is found, and in place of it: several turns of an
            // inner loop at once can stand in the way of the loop around it.
            let mut tries: Vec<Vec<Step>> = Vec::new();
            for steps in [&here.steps, &start] {
                for steps in TURNS.map(|turns| with(steps, turns)) {
                    if !tries.contains(&steps) {
                        tries.push(steps);
                    }
                }
            }
            // One that no rewrite can make is said and written down too: it
            // names the rewrite that is missing.
            let most = judge(&tries)?
                .into_iter()
                .max_by(|a, b| a.ratio.total_cmp(&b.ratio));
            here = most.filter(|b| b.ratio > here.ratio * GAIN).unwrap_or(here);
        }
        if here.ratio > best.ratio * GAIN {
            best = here;
        }
    }
    let mut verdict = Verdict::default();
    if !best.steps.is_empty() {
        // Once more, and longer: the best of many is partly the luckiest.
        verdict = version(plain, &best.steps)?.0;
        verdict.time(&before, &best.made, LONG)?;
    }
    Ok((best.steps, verdict))
}

/// The steps before the first loop is done several turns at once: none, all
/// functions in place of their calls, and each of the two with all loops as
/// one that can be.
fn starts(module: &Module) -> Vec<Vec<Step>> {
    let mut out = vec![Vec::new()];
    let whole = more(module, Vec::new(), &calls);
    for steps in [Vec::new(), whole] {
        let one = more(module, steps.clone(), &pairs);
        for steps in [steps, one] {
            if !out.contains(&steps) {
                out.push(steps);
            }
        }
    }
    out
}

/// `steps`, and then the first of those that `offer` names for what they
/// make, as long as there is one.
fn more(module: &Module, mut steps: Vec<Step>, offer: &dyn Fn(&Module) -> Vec<Step>) -> Vec<Step> {
    for _ in 0..MOST {
        let Ok((made, _)) = apply(module, &steps) else {
            break;
        };
        let can = |step: &Step| apply(&made, std::slice::from_ref(step)).is_ok();
        let Some(step) = offer(&made).into_iter().find(can) else {
            break;
        };
        steps.push(step);
    }
    steps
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
    use super::{broken, DIFFER, FAULT};

    #[test]
    fn what_ends_a_search() {
        let differ = format!("{DIFFER}: 1 and 2");
        assert!(broken(&differ, false) && broken(&differ, true));
        assert!(broken(FAULT, false) && !broken(FAULT, true));
        assert!(!broken("the program took more than 60s", false));
    }
}
