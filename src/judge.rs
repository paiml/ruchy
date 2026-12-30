//! `ruchy judge`: whether a faster version gives the same, which Lean
//! decides, and whether it is faster, which a clock decides.
//!
//! The version is a recipe (see [`crate::recipe`]). What is timed is the
//! whole program, both ways as `ruchy transpile` writes it and `rustc`
//! compiles it for this machine, in turns, so that a slow moment of the
//! machine falls on both.

use crate::clock::{build, compare, Timing, LONG};
use crate::ir::Module;
use crate::json::Json;
use crate::lean::{BUDGET, LEAN_VAR};
use crate::recipe::{self, Step};
use crate::types::Ty;
use crate::why::why;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// What a proof leaves out where functions call themselves.
const PILE: &str = "not part of the proof: how many calls can be in progress";
/// A difference this small is none.
pub(crate) const MARGIN: f64 = 0.02;

struct Args {
    file: String,
    recipe: String,
    record: Option<String>,
    by: Option<String>,
    lean: bool,
    code: bool,
    time: bool,
    search: bool,
    beam: Option<usize>,
    depth: Option<usize>,
    max_tries: Option<usize>,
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
        by: None,
        lean: false,
        code: false,
        time: true,
        search: false,
        beam: None,
        depth: None,
        max_tries: None,
    };
    let mut files = Vec::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || {
            rest.next()
                .cloned()
                .ok_or_else(|| (format!("`{arg}` takes a value"), 2))
        };
        let pos_usize = |flag: &str, raw: String| -> Result<usize, Stop> {
            raw.parse::<usize>()
                .ok()
                .filter(|&n| n >= 1)
                .ok_or_else(|| (format!("`{flag}` needs a positive integer"), 2))
        };
        match arg.as_str() {
            "--record" => out.record = Some(value()?),
            "--by" => out.by = Some(value()?),
            "--search" => out.search = true,
            "--beam" => {
                let raw = value()?;
                out.beam = Some(pos_usize("--beam", raw)?);
            }
            "--depth" => {
                let raw = value()?;
                out.depth = Some(pos_usize("--depth", raw)?);
            }
            "--max-tries" => {
                let raw = value()?;
                out.max_tries = Some(pos_usize("--max-tries", raw)?);
            }
            "--lean" => out.lean = true,
            "--code" => out.code = true,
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
    if out.search && (out.lean || out.code || !out.time) {
        return Err(("`--search` proves and times every version".to_string(), 2));
    }
    if !out.search && (out.beam.is_some() || out.depth.is_some() || out.max_tries.is_some()) {
        return Err((
            "`--beam`, `--depth` and `--max-tries` require `--search`".to_string(),
            2,
        ));
    }
    (out.file, out.recipe) = (file, recipe);
    Ok(out)
}

/// A program, and the functions the checker could not see to end.
pub(crate) struct Program {
    pub module: Module,
    pub fell: Vec<String>,
}

fn load(path: &str) -> Result<Program, String> {
    let src = std::fs::read_to_string(path).map_err(why(path))?;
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
pub(crate) struct Verdict {
    /// What is wrong with it, by the recipe or by Lean.
    pub refused: Option<String>,
    pub proof_seconds: f64,
    pub timing: Option<Timing>,
    pub note: Option<String>,
    /// Whether the limits on calls can matter, which no proof is about.
    pub pile: bool,
}

impl Verdict {
    /// What there is to say beside the proof and the times.
    fn notes(&self) -> impl Iterator<Item = &str> {
        let limits = self.pile.then_some(PILE);
        self.note.as_deref().into_iter().chain(limits)
    }

    pub fn word(&self) -> &'static str {
        if self.refused.is_some() {
            return "refused";
        }
        let Some(t) = self.timing else {
            return "proven";
        };
        let (more, less) = (1.0 + MARGIN, 1.0 - MARGIN);
        match (t.low, t.high) {
            (low, _) if low > more => "faster",
            (_, high) if high < less => "slower",
            (low, high) if low >= less && high <= more => "same speed",
            _ => "inconclusive",
        }
    }

    /// Times the two programs, if the second is right.
    pub fn time(
        &mut self,
        plain: &Path,
        fast: &Path,
        look: crate::clock::Look,
    ) -> Result<(), String> {
        self.timing = compare(plain, fast, look)?;
        if self.timing.is_none() {
            self.note = Some(crate::clock::TOO_SHORT.to_string());
        }
        Ok(())
    }
}

/// The report, and whether the version is right.
fn judge(args: &Args) -> Result<(String, bool), Stop> {
    let wrong = |e: String| (e, 1);
    let plain = load(&args.file).map_err(wrong)?;
    if args.search {
        return search(args, &plain).map_err(wrong);
    }
    let named = |e: String| (format!("{}: {e}", args.recipe), 1);
    let text = std::fs::read_to_string(&args.recipe).map_err(|e| named(e.to_string()))?;
    let steps = recipe::parse(&text).map_err(named)?;
    if args.lean {
        let (_, proof) = made(&plain, &steps).map_err(wrong)?;
        return Ok((proof, true));
    }
    // Building it would say so as well, but not each way through here builds.
    if plain
        .module
        .fns
        .iter()
        .any(|f| f.regs.iter().any(Ty::has_secret))
    {
        rust(&plain, &args.file).map_err(wrong)?;
    }
    let (mut verdict, fast) = version(&plain, &steps).map_err(wrong)?;
    if let Some(fast) = fast.as_ref().filter(|_| args.code) {
        record(args, &text, &verdict).map_err(wrong)?;
        let rust = rust(fast, &args.file).map_err(wrong)?;
        let limits = verdict.pile.then(|| format!("// {PILE}\n"));
        return Ok((limits.unwrap_or_default() + &rust, true));
    }
    if let Some(fast) = fast.filter(|_| args.time) {
        let dir = Folder::new().map_err(wrong)?;
        // The two at the same time: each waits for Lean and for `rustc`.
        let (a, b) = std::thread::scope(|s| {
            let other = s.spawn(|| program(&dir.0, "fast", &fast, &args.file));
            let plain = program(&dir.0, "plain", &plain, &args.file);
            (
                plain,
                other.join().unwrap_or(Err("a thread ended".to_string())),
            )
        });
        let (a, b) = (a.map_err(wrong)?, b.map_err(wrong)?);
        let failed = verdict.time(&a, &b, LONG);
        verdict.note = failed.as_ref().err().cloned().or(verdict.note);
        record(args, &text, &verdict).map_err(wrong)?;
        failed.map_err(wrong)?;
    } else {
        record(args, &text, &verdict).map_err(wrong)?;
    }
    Ok((said(&verdict), verdict.refused.is_none()))
}

/// Looks for a recipe, says what became of each, and writes down the best.
fn search(args: &Args, plain: &Program) -> Result<(String, bool), String> {
    // Before the work and not after it.
    if Path::new(&args.recipe).exists() {
        return Err(format!("{}: there is such a file", args.recipe));
    }
    let mut cfg = crate::search::SearchConfig::default();
    if let Some(beam) = args.beam {
        cfg.beam = beam;
    }
    if let Some(depth) = args.depth {
        cfg.max_depth = depth;
    }
    if let Some(max_tries) = args.max_tries {
        cfg.max_tries = max_tries;
    }
    let (steps, verdict) = crate::search::search_with(plain, &args.file, cfg, &mut |steps, v| {
        let text = recipe::text(steps);
        let speed = v
            .timing
            .map(|t| format!(" {:.2}x", t.ratio))
            .or(v.note.as_ref().map(|note| format!(" ({note})")))
            .unwrap_or_default();
        let line = format!(
            "{}: {}{speed}\n",
            text.trim_end().replace('\n', "; "),
            v.word()
        );
        // Now and not in the report: the search takes a while.
        eprint!("{line}");
        record(args, &text, v)
    })?;
    if steps.is_empty() {
        let why = verdict
            .note
            .map(|note| format!("no recipe is found: {note}\n"));
        let none = || "no recipe makes it faster\n".to_string();
        return Ok((why.unwrap_or_else(none), false));
    }
    let text = recipe::text(&steps);
    let out = format!("{text}{}", said(&verdict));
    if verdict.word() != "faster" {
        return Ok((out, false));
    }
    let file = std::fs::File::create_new(&args.recipe);
    file.and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| format!("{}: {e}", args.recipe))?;
    Ok((out, true))
}

/// The version that `steps` make of `plain`, and the proof that is right.
fn made(plain: &Program, steps: &[Step]) -> Result<(Program, String), String> {
    let (module, done) = recipe::apply(&plain.module, steps)?;
    // The types are no part of the theorem.
    module
        .verify_types()
        .map_err(why("the version is no program"))?;
    let proof = recipe::proof(&plain.module, &module, &done, "main")?;
    let fast = Program {
        module,
        fell: plain.fell.clone(),
    };
    Ok((
        fast,
        format!("-- lean/Ruchy {}\n{proof}", crate::lean_lib::key()),
    ))
}

/// The version that `steps` make, if there is one and Lean finds it right.
pub(crate) fn version(
    plain: &Program,
    steps: &[Step],
) -> Result<(Verdict, Option<Program>), String> {
    let mut verdict = Verdict::default();
    let (fast, proof) = match made(plain, steps) {
        Ok(made) => made,
        Err(e) => {
            verdict.refused = Some(e);
            return Ok((verdict, None));
        }
    };
    let start = Instant::now();
    verdict.refused = prove(&proof)?;
    verdict.proof_seconds = start.elapsed().as_secs_f64();
    let pile = [&plain.module, &fast.module].map(crate::rewrite::can_pile);
    verdict.pile = verdict.refused.is_none() && pile.contains(&true);
    let fast = verdict.refused.is_none().then_some(fast);
    Ok((verdict, fast))
}

/// A folder that goes when its owner does.
pub(crate) struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Result<Folder, String> {
        crate::temp::folder("judge").map(Folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The program built for this machine, without the checks Lean proves never
/// to fail.
pub(crate) fn program(dir: &Path, name: &str, p: &Program, file: &str) -> Result<PathBuf, String> {
    build(dir, name, &rust(p, file)?)
}

/// What Lean has against the proof, if anything.
pub(crate) fn prove(proof: &str) -> Result<Option<String>, String> {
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

fn said(v: &Verdict) -> String {
    if let Some(why) = &v.refused {
        return format!("refused: {}\n", why.trim_end());
    }
    let version = crate::vc::LEAN_VERSION;
    let mut out = format!(
        "proven by Lean {version} to give the same for every input ({:.1} s)\n",
        v.proof_seconds
    );
    if let Some(t) = v.timing {
        out += &format!(
            "{}: {:.2}x ({:.2} to {:.2}; {} pairs of runs, {:.1} ms before)\n",
            v.word(),
            t.ratio,
            t.low,
            t.high,
            t.pairs,
            t.before * 1e3
        );
    }
    for note in v.notes() {
        out += &format!("{note}\n");
    }
    out
}

/// The processor by its name: a speedup is about one, not about all of its
/// architecture. Empty where the system does not tell.
fn cpu() -> String {
    let all = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let value = |key: &str| {
        let line = all.lines().find(|l| l.starts_with(key))?;
        Some(line.split_once(':')?.1.trim().to_string())
    };
    // On arm64 there are only numbers.
    let part = || {
        Some(format!(
            "{} {}",
            value("CPU implementer")?,
            value("CPU part")?
        ))
    };
    value("model name").or_else(part).unwrap_or_default()
}

/// How wide the vectors are that `rustc` may use with `target-cpu=native`.
fn vector_bits() -> i64 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::arch::is_x86_feature_detected!("avx512f") {
            return 512;
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            return 256;
        }
    }
    128
}

/// Adds the try to the file that is asked for, one line of JSON each.
fn record(args: &Args, recipe: &str, v: &Verdict) -> Result<(), String> {
    let Some(path) = &args.record else {
        return Ok(());
    };
    let by = args.by.as_deref();
    let by = by.unwrap_or(if args.search { "search" } else { "person" });
    let program = std::fs::read(&args.file).map_err(|e| format!("{}: {e}", args.file))?;
    let mut all = vec![
        ("program", Json::Str(args.file.clone())),
        ("program_sha256", Json::Str(crate::lean::hex(&program))),
        ("kind", Json::Str("recipe".into())),
        ("try", Json::Str(recipe.to_string())),
        ("by", Json::Str(by.to_string())),
        ("arch", Json::Str(std::env::consts::ARCH.into())),
        ("cpu", Json::Str(cpu())),
        ("vector_bits", Json::Int(vector_bits())),
        ("lean", Json::Str(crate::vc::LEAN_VERSION.into())),
        ("ruchy", Json::Str(env!("CARGO_PKG_VERSION").into())),
        ("verdict", Json::Str(v.word().into())),
        ("proof_seconds", Json::Float(v.proof_seconds)),
    ];
    if let Some(why) = &v.refused {
        all.push(("refused", Json::Str(why.clone())));
    }
    let notes: Vec<&str> = v.notes().collect();
    if !notes.is_empty() {
        all.push(("note", Json::Str(notes.join("; "))));
    }
    if let Some(t) = v.timing {
        all.push(("speedup", Json::Float(t.ratio)));
        all.push(("low", Json::Float(t.low)));
        all.push(("high", Json::Float(t.high)));
        all.push(("pairs", Json::Int(t.pairs as i64)));
        all.push(("plain_seconds", Json::Float(t.before)));
    }
    let line = Json::Object(all.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path);
    let mut file = file.map_err(why(path))?;
    file.write_all(format!("{}\n", line.write()).as_bytes())
        .map_err(why(path))
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "judge_tests.rs"]
mod tests;
