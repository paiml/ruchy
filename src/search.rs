//! Looking for the recipe that makes a program fastest: each loop with a
//! loop inside is tried with several numbers of turns, each version proven
//! and timed, and the best number kept if it helps.

use crate::clock::{LONG, QUICK};
use crate::judge::{program, version, Folder, Program, Verdict};
use crate::recipe::{apply, nests, Step};
use std::path::PathBuf;

/// The numbers of turns that are tried.
const TURNS: [u32; 4] = [2, 4, 8, 16];
/// A step has to make the program this much faster to be kept.
const GAIN: f64 = 1.05;
/// How many versions are proven and built at a time.
const AT_ONCE: usize = 3;

/// Hears what came of a try.
type Tell<'a> = dyn FnMut(&[Step], &Verdict) -> Result<(), String> + 'a;

/// The best recipe, or none, and what came of it; `tell` hears of every try.
pub(crate) fn search(
    plain: &Program,
    file: &str,
    tell: &mut Tell,
) -> Result<(Vec<Step>, Verdict), String> {
    let dir = Folder::new()?;
    let before = program(&dir.0, "plain", plain, file)?;
    // The steps, what they make, and how much faster that is.
    let mut best: (Vec<Step>, PathBuf, f64) = (Vec::new(), before.clone(), 1.0);
    // The last loop first: a step moves the numbers of later loops only.
    for (place, (func, which)) in nests(&plain.module).into_iter().enumerate().rev() {
        let with = |turns| {
            let mut steps = best.0.clone();
            let func = func.clone();
            steps.push(Step { func, which, turns });
            steps
        };
        let tries: Vec<Vec<Step>> = TURNS.into_iter().map(with).collect();
        let tries: Vec<_> = tries
            .into_iter()
            .filter(|steps| apply(&plain.module, steps).is_ok())
            .collect();
        for (n, some) in tries.chunks(AT_ONCE).enumerate() {
            let name = |k: usize| format!("fast-{place}-{n}-{k}");
            for (steps, made) in some
                .iter()
                .zip(all(plain, some, &|k, p| program(&dir.0, &name(k), p, file)))
            {
                let (mut verdict, fast) = made?;
                if let Some(fast) = &fast {
                    verdict.time(&before, fast, QUICK)?;
                }
                tell(steps, &verdict)?;
                let wanted = match best.0.len() == steps.len() {
                    true => best.2,
                    false => best.2 * GAIN,
                };
                if let (Some(fast), Some(t)) = (fast, verdict.timing) {
                    if t.ratio > wanted {
                        best = (steps.clone(), fast, t.ratio);
                    }
                }
            }
        }
    }
    let mut verdict = Verdict::default();
    if !best.0.is_empty() {
        // Once more, and longer: the best of many is partly the luckiest.
        verdict = version(plain, &best.0)?.0;
        verdict.time(&before, &best.1, LONG)?;
    }
    Ok((best.0, verdict))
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
