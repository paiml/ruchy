//! Decides whether a function gets machine code, or a body compiled for
//! AVX2: for which slices it is faster than every version in safe Rust, and
//! what those cost that it is not for.

use super::avx2::Wide;
use super::machine::{self, Known, On};
use super::measure::{self, Speeds};
use super::source::Found;
use super::{gain, judge, judge_by, mark, pick, Bench, Judged, Verdict, Way};

/// What was timed, and what came of it.
pub(super) struct Decided {
    pub measured: measure::Measured,
    pub judged: Vec<Judged>,
    /// The body for the file.
    pub best: Option<usize>,
    pub said: String,
}

/// A way to be faster that not every processor has.
struct Fast<'a> {
    /// The body that has it from a length on, and `Way` for the rest.
    with: &'a dyn Fn(&Way, usize) -> Result<Way, String>,
    what: &'a str,
    about: String,
}

/// What came of the body with it.
struct Step {
    pub way: Way,
    /// Against the function as it is.
    pub judged: Judged,
    /// How fast it is, if it is kept.
    pub speeds: Option<Vec<Speeds>>,
    pub said: String,
}

impl Bench<'_> {
    /// Times the `ways`, which are safe Rust, and takes the best.
    pub fn safe(&self, ways: &[Way]) -> Result<Decided, String> {
        let measured = self.run(ways)?;
        let all = measured.ways.iter();
        let judged: Vec<Judged> = all.map(|w| judge(&measured.noise, w)).collect();
        Ok(Decided {
            best: pick(&judged, self.args.allow_tie),
            measured,
            judged,
            said: String::new(),
        })
    }

    /// The same with one more way: machine code, beside that for the
    /// processors `had`.
    pub fn asm(
        &self,
        known: &Known,
        had: Option<Vec<On>>,
        ways: &mut Vec<Way>,
    ) -> Result<Decided, String> {
        let here = std::env::consts::ARCH;
        let with = |safe: &Way, from: usize| {
            let mut on = had.clone().unwrap_or_default();
            on.push((here, from));
            self.with_code(known, &on, safe)
        };
        let first = ways.first();
        let first = first.ok_or("the mark names a safe version that ruchy does not have")?;
        ways.push(with(first, self.least())?);
        let out = self.safe(ways)?;
        let fast = Fast {
            with: &with,
            what: "machine code",
            about: known.about(here)?,
        };
        // Without its machine code for another processor it would be a loss.
        self.fast(&fast, ways, out, had.is_none())
    }

    /// The same with one more way: the best of the bodies `wides`, one for
    /// each of the `ways`, compiled for AVX2.
    pub fn avx2(&self, mut wides: Vec<Wide>, ways: &mut Vec<Way>) -> Result<Decided, String> {
        let safe = ways.len();
        for (k, wide) in wides.iter().enumerate() {
            // For every slice that has an element, so that all inputs tried
            // compare it, and not only those from some length on.
            ways.push(self.with_avx2(wide, &ways[k], 1)?);
        }
        let mut out = self.safe(ways)?;
        let best = best_wide(&self.args.lengths, &out.judged, safe);
        ways.swap(safe, safe + best);
        ways.truncate(safe + 1);
        out.judged.swap(safe, safe + best);
        out.judged.truncate(safe + 1);
        out.measured.ways.swap(safe, safe + best);
        out.measured.ways.truncate(safe + 1);
        let wide = wides.swap_remove(best);
        let fast = Fast {
            with: &|safe, from| self.with_avx2(&wide, safe, from),
            what: "AVX2",
            about: format!("`{}`, compiled a second time", wide.style),
        };
        self.fast(&fast, ways, out, true)
    }

    /// The shortest length that is timed.
    fn least(&self) -> usize {
        self.args.lengths.iter().min().copied().unwrap_or(0)
    }

    /// Puts what `machine` decides in the place of the last way.
    fn fast(
        &self,
        fast: &Fast,
        ways: &mut [Way],
        mut out: Decided,
        or_safe: bool,
    ) -> Result<Decided, String> {
        let last = ways.len() - 1;
        let step = self.decide(fast, ways, &out.judged)?;
        out.best = pick(&out.judged[..last], self.args.allow_tie).filter(|_| or_safe);
        if let Some(speeds) = step.speeds {
            out.best = Some(last);
            out.measured.ways[last] = speeds;
        }
        ways[last] = step.way;
        out.judged[last] = step.judged;
        out.said = step.said;
        Ok(out)
    }

    /// The body with the machine code on the processors `on`.
    pub fn with_code(&self, known: &Known, on: &[On], safe: &Way) -> Result<Way, String> {
        let words = known.words(on, safe.style)? + &safe.words;
        let body = known.body(on, &safe.body, self.found)?;
        Way::new(machine::STYLE, words, body, self.found, self.src, self.args)
    }

    /// Decides about the last of the `ways`, which is the fast one for every
    /// length that was timed; the others are safe Rust. From the length on
    /// where it is no slower than any of them it is kept, with the best of
    /// them for shorter slices and for other processors. That body is timed
    /// once more, against the fastest without for each length; all are in
    /// one program and take turns.
    fn decide(&self, fast: &Fast, ways: &[Way], judged: &[Judged]) -> Result<Step, String> {
        let (Some((trial, judged)), Some((way, ways))) = (judged.split_last(), ways.split_last())
        else {
            return Err("there is nothing to decide".into());
        };
        let about = format!("  {}: {}\n", fast.what, fast.about);
        let not = |why: &str| Step {
            way: way.clone(),
            judged: trial.clone(),
            speeds: None,
            said: format!("{about}  not kept: {why}\n"),
        };
        let win = machine::WIN;
        let best = fastest(judged);
        let Some(mut from) = from_length(&self.args.lengths, trial, judged) else {
            return Ok(not(&format!(
                "for no length {win} times as fast as every safe body"
            )));
        };
        let Some(mut first) = for_the_rest(&self.args.lengths, from, judged) else {
            return Ok(not("every safe body is slower than the function as it is, and other processors would run one"));
        };
        let mut again = true;
        let (last, paid, won, kept) = loop {
            let way = (fast.with)(&ways[first], from)?;
            let last = self.last_round(way, ways, &best, first, from)?;
            let paid = price(&self.args.lengths, from, &last.other);
            let slower = last.judged.verdict == Verdict::Slower || paid.is_none();
            // Where the fast one runs it must win, and lose nowhere.
            let won = last.there.verdict == Verdict::Faster;
            let kept = won && !slower;
            // A length the first round let through may have lost here. Once,
            // the longer ones are timed without it, with the same demands.
            let longer = longer(&self.args.lengths, from, &last.each).filter(|_| !kept && again);
            let next = longer.and_then(|n| Some((n, for_the_rest(&self.args.lengths, n, judged)?)));
            let Some(next) = next else {
                break (last, paid, won, kept);
            };
            (from, first) = next;
            again = false;
        };
        let mut said = format!(
            "  the body with {} against the fastest without, for each length:\n",
            fast.what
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
        let others = best.iter().flatten().filter(|k| **k != first);
        let mut all = measure::in_order(others.copied());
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

/// The fast body after its last timing.
struct Last {
    way: Way,
    speeds: Vec<Speeds>,
    /// Against the fastest without it for each shape, and their names.
    each: Judged,
    /// The same, for the lengths alone for which the fast one runs.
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

/// Which of the ways after the first `safe` is the best to go on with: one
/// that would be kept, if there is one.
pub(super) fn best_wide(lengths: &[usize], judged: &[Judged], safe: usize) -> usize {
    let (safe, wides) = judged.split_at(safe);
    let good = |k: &usize| from_length(lengths, &wides[*k], safe).is_some();
    let best = (0..wides.len()).max_by(|a, b| {
        let by_gain = gain(&wides[*a]).total_cmp(&gain(&wides[*b]));
        good(a).cmp(&good(b)).then(by_gain)
    });
    best.unwrap_or(0)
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

/// The shortest length above all those, from `from` on, for which the fast
/// body was slower than another one; `None` if it was for none of them, or
/// for the longest.
pub(super) fn longer(lengths: &[usize], from: usize, each: &Judged) -> Option<usize> {
    let lost = |shape: usize| each.speeds[shape].ratio < 1.0 / each.band[shape];
    let all = (0..lengths.len()).filter(|k| lengths[*k] >= from);
    let last = all.filter(|k| (2 * k..2 * k + 2).any(lost));
    let last = last.map(|k| lengths[k]).max()?;
    lengths.iter().copied().filter(|n| *n > last).min()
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
