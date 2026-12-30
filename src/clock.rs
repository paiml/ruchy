//! How much faster one program is than another, by runs of the two in
//! turns, so that a slow moment of the machine falls on both.

use crate::why::why;
use std::hash::{DefaultHasher, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long to look, and with how many pairs of runs.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub time: Duration,
    pub most: usize,
    pub fewest: usize,
}

/// For a verdict. With fewer than six pairs, no two of them hold the median
/// between them 19 times in 20.
pub(crate) const LONG: Look = Look {
    time: Duration::from_secs(8),
    most: 25,
    fewest: 7,
};
/// To choose between versions (used in tests).
#[cfg(all(test, not(target_family = "wasm")))]
pub(crate) const QUICK: Look = Look {
    time: Duration::from_secs(1),
    most: 9,
    fewest: 6,
};
/// A run shorter than this is mostly the start of a process.
const SHORT: Duration = Duration::from_millis(5);
/// What is said of a program that is `SHORT`.
pub(crate) const TOO_SHORT: &str = "the program is too short to time";
/// What a program may take before it is stopped.
const LIMIT: Duration = Duration::from_secs(60);

/// The middle ratio of the first program's time to the second's, and the
/// bounds that hold it 19 times in 20.
#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Timing {
    pub ratio: f64,
    pub low: f64,
    pub high: f64,
    pub pairs: usize,
    /// The median time of the first program, in seconds.
    pub before: f64,
}

/// A program built for this machine.
pub(crate) fn build(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    let at = |e: std::io::Error| format!("{}: {e}", dir.display());
    let (source, exe) = (dir.join(format!("{name}.rs")), dir.join(name));
    std::fs::write(&source, text).map_err(at)?;
    let out = Command::new("rustc")
        .args([
            "-C",
            "opt-level=3",
            "-C",
            "target-cpu=native",
            "--edition",
            "2021",
            "-o",
        ])
        .args([&exe, &source])
        .stdin(Stdio::null())
        .output()
        .map_err(why("rustc"))?;
    if !out.status.success() {
        return Err(format!(
            "rustc refuses {name}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(exe)
}

/// What a program said: how much, the start of it, and a number that tells
/// one text from another.
#[derive(PartialEq)]
#[cfg_attr(test, derive(Debug))]
struct Said {
    size: usize,
    hash: u64,
    start: String,
}

/// All a program says, of which not all is kept: it can be much.
fn listen(mut pipe: impl Read) -> std::io::Result<Said> {
    let (mut size, mut hash, mut start) = (0, DefaultHasher::new(), Vec::new());
    let mut some = vec![0; 1 << 16];
    loop {
        let n = pipe.read(&mut some)?;
        if n == 0 {
            break;
        }
        size += n;
        hash.write(&some[..n]);
        let kept = n.min(2000 - start.len().min(2000));
        start.extend_from_slice(&some[..kept]);
    }
    Ok(Said {
        size,
        hash: hash.finish(),
        start: String::from_utf8_lossy(&start).into_owned(),
    })
}

/// What a program says, and how long it took.
fn run(exe: &Path, limit: Duration) -> Result<(Said, Duration), String> {
    let start = Instant::now();
    let child = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = child.map_err(why(&exe.to_string_lossy()))?;
    // A pipe that nobody reads would stop a program that says much.
    let pipe = child.stdout.take().ok_or("the program has no output")?;
    let said = std::thread::spawn(move || listen(pipe));
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if start.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the program took more than {limit:?}"));
            }
            None => std::thread::sleep(Duration::from_micros(50)),
        }
    };
    let took = start.elapsed();
    let said = said.join().map_err(|_| "a thread ended")?;
    let said = said.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(FAULT.to_string());
    }
    Ok((said, took))
}

/// Whether a program runs long enough to be timed; an error if it fails.
pub(crate) fn lasts(exe: &Path) -> Result<bool, String> {
    // Twice: the first start of a file can be slow.
    let mut best = run(exe, LIMIT)?.1.min(run(exe, LIMIT)?.1);
    // On a busy machine every start can be. Where it is close, more tell.
    for _ in 0..8 {
        if best < SHORT || best > 10 * SHORT {
            break;
        }
        best = best.min(run(exe, LIMIT)?.1);
    }
    Ok(best >= SHORT)
}

/// How the error begins that says so.
pub(crate) const DIFFER: &str = "the two programs differ";

pub(crate) const FAULT: &str = "the program stopped with a fault";

/// Times `a` against `b`, or not at all when `a` is too short for it. They
/// have to say the same.
pub(crate) fn compare(a: &Path, b: &Path, look: Look) -> Result<Option<Timing>, String> {
    let ((said, first), (other, second)) = (run(a, LIMIT)?, run(b, LIMIT)?);
    if said != other {
        return Err(format!(
            "{DIFFER}, which the proof excludes: this is a bug of ruchy\n{}{}",
            said.start, other.start
        ));
    }
    let pairs = look.time.as_secs_f64() / (first + second).as_secs_f64().max(1e-6);
    let pairs = (pairs as usize).clamp(look.fewest, look.most);
    let (mut ratios, mut times) = (Vec::new(), Vec::new());
    collect_pairs(a, b, pairs, &mut ratios, &mut times)?;
    Ok(summarize(&ratios, &times, first.as_secs_f64()))
}

/// Progressive paired-run stages for adaptive head-to-head comparison:
/// 6 pairs (fast screen) -> 13 pairs (`outside=2`) -> 25 pairs (`outside=7`).
pub(crate) const ADAPTIVE_STAGES: [usize; 3] = [6, 13, 25];

/// Times `a` against `b` using progressive paired runs (6 -> 13 -> 25 pairs),
/// escalating only when the point estimate beats `1.0 + margin` while the
/// 95% CI still straddles `1.0 + margin`, capped at `LONG.time`.
pub(crate) fn compare_adaptive(a: &Path, b: &Path, margin: f64) -> Result<Option<Timing>, String> {
    let ((said, first), (other, _)) = (run(a, LIMIT)?, run(b, LIMIT)?);
    if said != other {
        return Err(format!(
            "{DIFFER}, which the proof excludes: this is a bug of ruchy\n{}{}",
            said.start, other.start
        ));
    }
    let started = Instant::now();
    let (mut ratios, mut times) = (Vec::new(), Vec::new());
    let mut last = None;
    for &target in &ADAPTIVE_STAGES {
        let add = target.saturating_sub(ratios.len());
        if add > 0 {
            collect_pairs(a, b, add, &mut ratios, &mut times)?;
        }
        let Some(timing) = summarize(&ratios, &times, first.as_secs_f64()) else {
            return Ok(None);
        };
        last = Some(timing);
        if !needs_more_pairs(&timing, margin) || started.elapsed() >= LONG.time {
            break;
        }
    }
    Ok(last)
}

/// Runs `count` interleaved pairs `(a, b)` / `(b, a)` and appends ratios `t(a)/t(b)`.
fn collect_pairs(
    a: &Path,
    b: &Path,
    count: usize,
    ratios: &mut Vec<f64>,
    times: &mut Vec<f64>,
) -> Result<(), String> {
    let base = ratios.len();
    for offset in 0..count {
        let n = base + offset;
        // The first of a pair is `a` every other time.
        let (x, y) = if n.is_multiple_of(2) { (a, b) } else { (b, a) };
        let (x, y) = (
            run(x, LIMIT)?.1.as_secs_f64(),
            run(y, LIMIT)?.1.as_secs_f64(),
        );
        let (x, y) = if n.is_multiple_of(2) { (x, y) } else { (y, x) };
        ratios.push(if y == 0.0 { f64::INFINITY } else { x / y });
        times.push(x);
    }
    Ok(())
}

/// Computes median ratio and exact 95% sign-test confidence interval from paired runs.
pub(crate) fn summarize(ratios: &[f64], times: &[f64], first: f64) -> Option<Timing> {
    if ratios.is_empty() || times.len() != ratios.len() || ratios.iter().any(|r| !r.is_finite()) {
        return None;
    }
    let mut ratios = ratios.to_vec();
    let mut times = times.to_vec();
    ratios.sort_by(f64::total_cmp);
    times.sort_by(f64::total_cmp);
    // By the fastest run: on a busy machine any other can be long.
    if times[0].min(first) < SHORT.as_secs_f64() {
        return None;
    }
    let pairs = ratios.len();
    let out = outside(pairs);
    Some(Timing {
        ratio: middle(&ratios),
        low: ratios[out],
        high: ratios[pairs - 1 - out],
        pairs,
        before: middle(&times),
    })
}

/// True when `timing` looks promising (`ratio > 1 + margin`) yet its 95% CI
/// lower bound has not cleared `1 + margin` (straddling noise band).
pub(crate) fn needs_more_pairs(t: &Timing, margin: f64) -> bool {
    let gate = 1.0 + margin;
    t.ratio > gate && t.low <= gate
}

/// The median of sorted values. Of an even number it is between the middle
/// two: the upper one alone makes every ratio look too good.
fn middle(sorted: &[f64]) -> f64 {
    let n = sorted.len();
    (sorted[(n - 1) / 2] + sorted[n / 2]) / 2.0
}

/// How many of `n` sorted values can be left out at each end, so that
/// what is left holds the true median 19 times in 20.
fn outside(n: usize) -> usize {
    // The chance that at most k of n values are below the median.
    let (mut below, mut term) = (0.0, 0.5_f64.powi(n as i32));
    let mut k = 0;
    while k < n / 2 && 2.0 * (below + term) <= 0.05 {
        below += term;
        term *= (n - k) as f64 / (k + 1) as f64;
        k += 1;
    }
    k.saturating_sub(1)
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "clock_tests.rs"]
mod tests;
