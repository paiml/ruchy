//! `ruchy judge`: whether a faster version gives the same, which Lean
//! decides, and whether it is faster, which a clock decides.
//!
//! The version is a recipe (see [`crate::recipe`]). What is timed is the
//! whole program, both ways as `ruchy transpile` writes it and `rustc`
//! compiles it for this machine, in turns, so that a slow moment of the
//! machine falls on both.

use crate::ir::Module;
use crate::json::Json;
use crate::lean::{BUDGET, LEAN_VAR};
use crate::recipe;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The most and the fewest pairs of runs. With fewer than six, no two of
/// them hold the median between them 19 times in 20.
const PAIRS: (usize, usize) = (25, 7);
/// About how long the pairs take together.
const TIMING: Duration = Duration::from_secs(8);
/// A run shorter than this is mostly the start of a process.
const SHORT: Duration = Duration::from_millis(5);
/// What a program may take before it is stopped.
const LIMIT: Duration = Duration::from_secs(60);
/// A difference this small is none.
const MARGIN: f64 = 0.02;

struct Args {
    file: String,
    recipe: String,
    record: Option<String>,
    by: String,
    lean: bool,
    time: bool,
}

/// Why it stopped, and the status to stop with.
type Stop = (String, u8);

pub(crate) fn cli(args: &[String], help: &str) -> (Result<String, String>, u8) {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return (Ok(help.to_string()), 0);
    }
    match parse(args, help).and_then(|a| judge(&a)) {
        Ok((text, true)) => (Ok(text), 0),
        Ok((text, false)) => (Ok(text), 1),
        Err((e, status)) => (Err(format!("judge: {}\n", e.trim_end())), status),
    }
}

fn parse(args: &[String], help: &str) -> Result<Args, Stop> {
    let mut out = Args {
        file: String::new(),
        recipe: String::new(),
        record: None,
        by: "person".to_string(),
        lean: false,
        time: true,
    };
    let mut files = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| (format!("`{arg}` takes a value"), 2))
        };
        match arg.as_str() {
            "--record" => out.record = Some(value()?),
            "--by" => out.by = value()?,
            "--lean" => out.lean = true,
            "--no-timing" => out.time = false,
            other if other.starts_with("--") => {
                return Err((format!("unknown option `{other}`"), 2))
            }
            file => files.push(file.to_string()),
        }
    }
    let Ok([file, recipe]) = <[String; 2]>::try_from(files) else {
        return Err((help.to_string(), 2));
    };
    (out.file, out.recipe) = (file, recipe);
    Ok(out)
}

/// A program, and the functions the checker could not see to end.
struct Program {
    module: Module,
    fell: Vec<String>,
}

fn load(path: &str) -> Result<Program, String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let at = |e: &dyn std::fmt::Display| format!("{path}:{e}");
    let ast = crate::parse::parse(&src).map_err(|e| at(&e))?;
    let typed = crate::check::check(&ast).map_err(|e| at(&e))?;
    let module = crate::lower::lower(&typed);
    module.verify().map_err(|e| at(&e))?;
    Ok(Program {
        module,
        fell: crate::total::fallback_names(&typed),
    })
}

/// What came of a try.
#[derive(Default)]
struct Verdict {
    /// Lean's answer: nothing, or what is wrong.
    refused: Option<String>,
    proof_seconds: f64,
    /// The middle ratio of the plain time to the fast one, and the bounds
    /// that hold it 19 times in 20.
    ratio: Option<[f64; 3]>,
    pairs: usize,
    /// The median time of the plain program, in seconds.
    plain: f64,
    note: Option<String>,
}

impl Verdict {
    fn word(&self) -> &'static str {
        match (&self.refused, self.ratio) {
            (Some(_), _) => "refused",
            (None, None) => "proven",
            (None, Some([_, low, _])) if low > 1.0 + MARGIN => "faster",
            (None, Some([_, _, high])) if high < 1.0 - MARGIN => "slower",
            (None, Some([_, low, high])) if low >= 1.0 - MARGIN && high <= 1.0 + MARGIN => {
                "same speed"
            }
            (None, Some(_)) => "inconclusive",
        }
    }
}

/// The report, and whether the version is right.
fn judge(args: &Args) -> Result<(String, bool), Stop> {
    let wrong = |e: String| (e, 1);
    let plain = load(&args.file).map_err(wrong)?;
    let text =
        std::fs::read_to_string(&args.recipe).map_err(|e| (format!("{}: {e}", args.recipe), 1))?;
    let steps = recipe::parse(&text).map_err(|e| (format!("{}: {e}", args.recipe), 1))?;
    let mut verdict = Verdict::default();
    let mut fast = Module {
        types: plain.module.types.clone(),
        fns: Vec::new(),
    };
    match recipe::apply(&plain.module, &steps) {
        Err(e) => verdict.refused = Some(e),
        Ok((module, done)) => {
            module
                .verify()
                .map_err(|e| (format!("the version is no program: {e}"), 1))?;
            let lib = crate::lean_lib::key();
            let proof = recipe::proof(&plain.module, &module, &done, "main").map_err(wrong)?;
            let proof = format!("-- lean/Ruchy {lib}\n{proof}");
            if args.lean {
                return Ok((proof, true));
            }
            let start = Instant::now();
            verdict.refused = prove(&proof).map_err(wrong)?;
            verdict.proof_seconds = start.elapsed().as_secs_f64();
            fast = module;
        }
    }
    if verdict.refused.is_none() && args.time {
        let fast = Program {
            module: fast,
            fell: plain.fell.clone(),
        };
        time(&plain, &fast, &args.file, &mut verdict).map_err(wrong)?;
    }
    if let Some(path) = &args.record {
        record(path, args, &text, &verdict).map_err(wrong)?;
    }
    Ok((said(&verdict), verdict.refused.is_none()))
}

/// What Lean has against the proof, if anything.
fn prove(proof: &str) -> Result<Option<String>, String> {
    let lean = std::env::var_os(LEAN_VAR).ok_or_else(|| {
        let version = crate::vc::LEAN_VERSION;
        format!(
            "nothing is judged without Lean: {LEAN_VAR} is to name the binary of Lean {version}"
        )
    })?;
    let lib = crate::lean_lib::library(&lean)?;
    let printed = crate::lean::check_with(&lean, proof, BUDGET, &lib.path)?;
    Ok(match crate::vc::rests_on_logic("same", &printed) {
        true => None,
        false if printed.trim().is_empty() => Some("Lean did not finish".to_string()),
        false => Some(printed.chars().take(1500).collect()),
    })
}

/// The Rust of a program, without the checks Lean proves never to fail.
fn rust(p: &Program, file: &str) -> Result<String, String> {
    let mut found = crate::oblige::all(&p.module, &p.fell);
    crate::sites::check(&p.module.dump(), &found)?;
    crate::cli::with_lean(&p.module, &mut found)?;
    crate::oblige::secret(&p.module, &found)?;
    crate::rust::emit_proven(&p.module, file, &found)
}

/// A program built for this machine.
fn build(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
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
        .map_err(|e| format!("rustc: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "rustc refuses {name}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(exe)
}

/// What a program says, and how long it took.
fn run(exe: &Path, limit: Duration) -> Result<(String, Duration), String> {
    let start = Instant::now();
    let child = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = child.map_err(|e| format!("{}: {e}", exe.display()))?;
    // Few programs say more than a pipe holds; one that does is stopped.
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("the program took more than {limit:?}"));
        }
        std::thread::sleep(Duration::from_micros(50));
    }
    let took = start.elapsed();
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("the program stopped with a fault".to_string());
    }
    Ok((String::from_utf8_lossy(&out.stdout).into_owned(), took))
}

fn time(plain: &Program, fast: &Program, file: &str, verdict: &mut Verdict) -> Result<(), String> {
    let dir = crate::temp::folder("judge")?;
    let done = timed(&dir, plain, fast, file, verdict);
    let _ = std::fs::remove_dir_all(&dir);
    done
}

fn timed(
    dir: &Path,
    plain: &Program,
    fast: &Program,
    file: &str,
    verdict: &mut Verdict,
) -> Result<(), String> {
    // The two at the same time: each waits for Lean and for `rustc`.
    let made = |name: &str, p: &Program| build(dir, name, &rust(p, file)?);
    let (a, b) = std::thread::scope(|s| {
        let other = s.spawn(|| made("fast", fast));
        (made("plain", plain), other.join())
    });
    let (a, b) = (a?, b.map_err(|_| "a thread ended".to_string())??);
    let ((said, first), (other, second)) = (run(&a, LIMIT)?, run(&b, LIMIT)?);
    if said != other {
        return Err(format!("the two programs differ, which the proof excludes: this is a bug of ruchy\n{said}{other}"));
    }
    let pair = (first + second).as_secs_f64().max(1e-6);
    let pairs = ((TIMING.as_secs_f64() / pair) as usize).clamp(PAIRS.1, PAIRS.0);
    let (mut ratios, mut times) = (Vec::new(), Vec::new());
    for n in 0..pairs {
        // The first of a pair is the plain one every other time.
        let (x, y) = if n % 2 == 0 { (&a, &b) } else { (&b, &a) };
        let (x, y) = (
            run(x, LIMIT)?.1.as_secs_f64(),
            run(y, LIMIT)?.1.as_secs_f64(),
        );
        let (x, y) = if n % 2 == 0 { (x, y) } else { (y, x) };
        ratios.push(x / y);
        times.push(x);
    }
    ratios.sort_by(f64::total_cmp);
    times.sort_by(f64::total_cmp);
    let out = outside(pairs);
    verdict.ratio = Some([ratios[pairs / 2], ratios[out], ratios[pairs - 1 - out]]);
    verdict.pairs = pairs;
    verdict.plain = times[pairs / 2];
    if verdict.plain < SHORT.as_secs_f64() {
        verdict.ratio = None;
        verdict.note = Some("the program is too short to time".to_string());
    }
    Ok(())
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

fn said(v: &Verdict) -> String {
    if let Some(why) = &v.refused {
        return format!("refused: {}\n", why.trim_end());
    }
    let version = crate::vc::LEAN_VERSION;
    let mut out = format!(
        "proven by Lean {version} to give the same for every input ({:.1} s)\n",
        v.proof_seconds
    );
    if let Some([ratio, low, high]) = v.ratio {
        out += &format!(
            "{}: {ratio:.2}x ({low:.2} to {high:.2}; {} pairs of runs, {:.1} ms before)\n",
            v.word(),
            v.pairs,
            v.plain * 1e3
        );
    }
    if let Some(note) = &v.note {
        out += &format!("{note}\n");
    }
    out
}

/// Adds the try to a file, one line of JSON each.
fn record(path: &str, args: &Args, recipe: &str, v: &Verdict) -> Result<(), String> {
    let program = std::fs::read(&args.file).map_err(|e| format!("{}: {e}", args.file))?;
    let mut all = vec![
        ("program", Json::Str(args.file.clone())),
        ("program_sha256", Json::Str(crate::lean::hex(&program))),
        ("kind", Json::Str("recipe".into())),
        ("try", Json::Str(recipe.to_string())),
        ("by", Json::Str(args.by.clone())),
        ("arch", Json::Str(std::env::consts::ARCH.into())),
        ("lean", Json::Str(crate::vc::LEAN_VERSION.into())),
        ("ruchy", Json::Str(env!("CARGO_PKG_VERSION").into())),
        ("verdict", Json::Str(v.word().into())),
        ("proof_seconds", Json::Float(v.proof_seconds)),
    ];
    if let Some(why) = &v.refused {
        all.push(("refused", Json::Str(why.clone())));
    }
    if let Some([ratio, low, high]) = v.ratio {
        all.push(("speedup", Json::Float(ratio)));
        all.push(("low", Json::Float(low)));
        all.push(("high", Json::Float(high)));
        all.push(("pairs", Json::Int(v.pairs as i64)));
        all.push(("plain_seconds", Json::Float(v.plain)));
    }
    let line = Json::Object(all.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    let mut file = file.map_err(|e| format!("{path}: {e}"))?;
    file.write_all(format!("{}\n", line.write()).as_bytes())
        .map_err(|e| format!("{path}: {e}"))
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "judge_tests.rs"]
mod tests;
