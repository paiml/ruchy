//! Decides whether a function gets machine code: for which slices it is
//! faster than every version in safe Rust, and what those cost that it is
//! not for.

use super::machine::{self, Known, On};
use super::measure::{self, Speeds};
use super::source::Found;
use super::{judge, judge_by, mark, Bench, Judged, Verdict, Way};

/// What came of the body with machine code.
pub(super) struct Step {
    pub way: Way,
    /// Against the function as it is.
    pub judged: Judged,
    /// How fast it is, if it is kept.
    pub speeds: Option<Vec<Speeds>>,
    pub said: String,
}

impl Bench<'_> {
    /// The body with the machine code on the processors `on`.
    pub fn with_code(&self, known: &Known, on: &[On], safe: &Way) -> Result<Way, String> {
        let words = known.words(on, safe.style)? + &safe.words;
        let body = known.body(on, &safe.body, self.found)?;
        Way::new(machine::STYLE, words, body, self.found, self.src, self.args)
    }

    /// Decides about the machine code. The last of the `ways` calls it for
    /// every length that was timed; the others are safe Rust. From the
    /// length on where it is no slower than any of them it is kept, with
    /// the best of them for shorter slices and for other processors `on`
    /// which it has no code. That body is timed once more, against the
    /// fastest without for each length; all are in one program and take
    /// turns.
    pub fn machine(
        &self,
        known: &Known,
        on: &[On],
        ways: &[Way],
        judged: &[Judged],
    ) -> Result<Step, String> {
        let here = std::env::consts::ARCH;
        let (Some((trial, judged)), Some((way, ways))) = (judged.split_last(), ways.split_last())
        else {
            return Err("there is nothing to decide".into());
        };
        let about = format!("  machine code: {}\n", known.about(here)?);
        let not = |why: &str| Step {
            way: way.clone(),
            judged: trial.clone(),
            speeds: None,
            said: format!("{about}  not kept: {why}\n"),
        };
        let win = machine::WIN;
        let best = fastest(judged);
        let Some(from) = from_length(&self.args.lengths, trial, judged) else {
            return Ok(not(&format!(
                "for no length {win} times as fast as every safe body"
            )));
        };
        let Some(first) = for_the_rest(&self.args.lengths, from, judged) else {
            return Ok(not("every safe body is slower than the function as it is, and other processors would run one"));
        };
        let mut on = on.to_vec();
        on.push((here, from));
        let way = self.with_code(known, &on, &ways[first])?;
        let last = self.last_round(way, ways, &best, first, from)?;
        let paid = price(&self.args.lengths, from, &last.other);
        let slower = last.judged.verdict == Verdict::Slower || paid.is_none();
        // Where the machine code runs it must win, and lose nowhere.
        let won = last.there.verdict == Verdict::Faster;
        let kept = won && !slower;
        let mut said = String::from(
            "  the body with machine code against the fastest without, for each length:\n",
        );
        let shapes = measure::shapes(self.found, &self.args.lengths);
        for ((s, shape), rival) in last.each.speeds.iter().zip(&shapes).zip(&last.rivals) {
            said += &format!("  {rival:<19} {shape}: {:.3}x\n", s.ratio);
        }
        said += &about;
        let safe = ways[first].style;
        said += &match (kept, won) {
            (true, _) => format!(
                "  kept from {from} long on; shorter slices and other processors have `{safe}`, \
                 and the test of the length costs up to {:.1} ns\n",
                paid.unwrap_or(0.0)
            ),
            (_, false) => {
                format!(
                    "  not kept: not {win} times as fast as every safe body for a length from {from} on, \
                     or slower than one\n"
                )
            }
            _ => format!("  not kept: slower than `{safe}` or the original for a length\n"),
        };
        Ok(Step {
            way: last.way,
            judged: last.judged,
            speeds: kept.then_some(last.speeds),
            said,
        })
    }

    /// Times `way` against the body `first` of `ways` and the fastest of
    /// them for each shape.
    fn last_round(
        &self,
        way: Way,
        ways: &[Way],
        best: &[Option<usize>],
        first: usize,
        from: usize,
    ) -> Result<Last, String> {
        let mut all: Vec<usize> = best.iter().flatten().copied().collect();
        all.retain(|k| *k != first);
        all.sort_unstable();
        all.dedup();
        all.insert(0, first);
        let mut timed: Vec<Way> = all.iter().map(|k| ways[*k].clone()).collect();
        timed.push(way);
        let mut measured = self.run(&timed)?;
        let (Some(way), Some(speeds)) = (timed.pop(), measured.ways.pop()) else {
            return Err("there is nothing to time".into());
        };
        // Where the function as it is was the fastest, it is the rival.
        let place = |b: &Option<usize>| b.and_then(|b| all.iter().position(|k| *k == b));
        let rivals: Vec<Option<usize>> = best.iter().map(place).collect();
        let one = |start: usize, shape: usize, rival: Option<usize>| match rival {
            Some(k) => speeds[start][shape].over(&measured.ways[k][start][shape]),
            None => speeds[start][shape],
        };
        let over = |rivals: &[Option<usize>]| -> Vec<Speeds> {
            let row = |start| {
                let all = rivals.iter().enumerate();
                all.map(|(shape, k)| one(start, shape, *k)).collect()
            };
            (0..speeds.len()).map(row).collect()
        };
        let long = |shape: &usize| self.args.lengths[shape / 2] >= from;
        let there: Vec<usize> = (0..rivals.len()).filter(long).collect();
        let only = |all: &[Speeds]| -> Vec<Speeds> {
            let row = |row: &Speeds| there.iter().map(|shape| row[*shape]).collect();
            all.iter().map(row).collect()
        };
        let (each, other) = (over(&rivals), over(&vec![Some(0); rivals.len()]));
        let named = |k: &Option<usize>| k.map_or("original", |k| timed[k].style);
        Ok(Last {
            there: judge_by(machine::WIN, &only(&measured.noise), &only(&each)),
            each: judge(&measured.noise, &each),
            other: judge(&measured.noise, &other),
            judged: judge(&measured.noise, &speeds),
            rivals: rivals.iter().map(named).collect(),
            way,
            speeds,
        })
    }
}

/// The body with machine code after its last timing.
struct Last {
    way: Way,
    speeds: Vec<Speeds>,
    /// Against the fastest without it for each shape, and their names.
    each: Judged,
    /// The same, for the lengths alone for which the machine code runs.
    there: Judged,
    rivals: Vec<&'static str>,
    /// Against the safe version it has in it.
    other: Judged,
    /// Against the function as it is.
    judged: Judged,
}

/// The body that was the fastest for each shape; none where that is the
/// function as it is.
pub(super) fn fastest(judged: &[Judged]) -> Vec<Option<usize>> {
    let shapes = judged.first().map_or(0, |j| j.speeds.len());
    let best = |shape: usize| {
        let ratio = |k: &usize| judged[*k].speeds[shape].ratio;
        let k = (0..judged.len()).max_by(|a, b| ratio(a).total_cmp(&ratio(b)))?;
        (ratio(&k) > 1.0).then_some(k)
    };
    (0..shapes).map(best).collect()
}

/// The shortest length from which on machine code is not slower than any
/// safe body, if it is much faster than all of them for one length.
pub(super) fn from_length(lengths: &[usize], code: &Judged, safe: &[Judged]) -> Option<usize> {
    let over = |shape: usize| {
        let all = safe.iter().map(|j| j.speeds[shape].ratio);
        code.speeds[shape].ratio / all.fold(1.0, f64::max)
    };
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    order.sort_by_key(|k| std::cmp::Reverse(lengths[*k]));
    let level = |k: &usize| (2 * k..2 * k + 2).all(|shape| over(shape) >= 1.0 / code.band[shape]);
    let from: Vec<usize> = order.into_iter().take_while(level).collect();
    let won = |k: &usize| (2 * k..2 * k + 2).any(|shape| over(shape) >= machine::WIN);
    let shortest = from.iter().map(|k| lengths[*k]).min();
    shortest.filter(|_| from.iter().any(won))
}

/// The most nanoseconds a slice shorter than `from` pays for the test of
/// its length, against the safe body alone. None if that is too much, or
/// if a longer one is slower.
pub(super) fn price(lengths: &[usize], from: usize, other: &Judged) -> Option<f64> {
    let mut most = 0.0;
    for (shape, s) in other.speeds.iter().enumerate() {
        let short = lengths[shape / 2] < from;
        let paid = s.after - s.before;
        if s.ratio < 1.0 / other.band[shape] && !(short && paid <= machine::PRICE) {
            return None;
        }
        if short {
            most = paid.max(most);
        }
    }
    Some(most)
}

/// The safe body for slices shorter than `from`, the best for those that
/// were timed. It is not slower than the function as it is for any length:
/// other processors have it for all.
pub(super) fn for_the_rest(lengths: &[usize], from: usize, safe: &[Judged]) -> Option<usize> {
    let short = |shape: &usize| lengths[shape / 2] < from;
    let gain = |k: &usize| -> f64 {
        let all = safe[*k].speeds.iter().enumerate();
        let some = lengths.iter().any(|n| *n < from);
        all.filter(|(shape, _)| !some || short(shape))
            .map(|(_, s)| s.ratio)
            .product()
    };
    (0..safe.len())
        .filter(|k| safe[*k].verdict != Verdict::Slower)
        .max_by(|a, b| gain(a).total_cmp(&gain(b)))
}

/// The processors for which the function has machine code, and the name of
/// its safe version.
pub(super) fn already<'a>(
    known: &Known,
    found: &Found,
    src: &'a str,
) -> Result<Option<(Vec<On<'a>>, &'a str)>, String> {
    let here = std::env::consts::ARCH;
    if !known.has(here) {
        return Err(format!(
            "there is no proven machine code for {here} that does this, only for {}",
            known.processors()
        ));
    }
    let first = src[found.body.clone()].trim_start().lines().next();
    let Some(mark) = first.and_then(mark).filter(|m| m.style == machine::STYLE) else {
        return Ok(None);
    };
    let on = known.marked(&mark.words)?;
    if on.iter().any(|(arch, _)| *arch == here) {
        return Err(format!(
            "the function has the machine code for {here} already; `--check` compares it"
        ));
    }
    Ok(Some((on, machine::safe_of(&mark.words))))
}
