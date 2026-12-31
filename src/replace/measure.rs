//! Builds the original and the candidates into one program with `rustc`,
//! compares what they give, and times them.

use super::source::{Found, RustTy};
use crate::ir::Func;
use crate::ordered::Set;
use crate::types::{Size, Ty};
use crate::why::{why, why_at};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HARNESS: &str = include_str!("harness.txt");
/// Random inputs of each comparison, besides the edges.
const SAMPLES: u32 = 2_000_000;
/// How often each body is timed. The tests run a debug build, and need no
/// fine answer: whoever measures runs a release build.
const ROUNDS: u32 = if cfg!(debug_assertions) { 15 } else { 101 };
/// How often the timing program is started.
const STARTS: usize = 3;
/// What a program may take before it is stopped.
const LIMIT: Duration = Duration::from_secs(120);

pub(super) struct Job<'a> {
    pub name: &'a str,
    pub func: &'a Func,
    pub found: &'a Found,
    /// The whole file as it is.
    pub original: &'a str,
    /// The whole file with each candidate in it.
    pub candidates: &'a [String],
    pub edition: &'a str,
    pub range: Option<(f64, f64)>,
    /// The definition states a new order of float sums.
    pub new_order: bool,
    /// How long the slices of the timings are.
    pub lengths: &'a [usize],
    /// Numbers of the source, where a comparison may turn.
    pub numbers: Vec<f64>,
    /// The whole ones among them, each as it is.
    pub whole: &'a [i128],
    /// The lengths of slices around which a body may do something else.
    pub turning: &'a [usize],
    /// Cases with what the interpreter gives.
    pub spec: String,
    /// An input of `n` elements, where `generator` would not give what the
    /// function is for: see `machine::Known`.
    pub usual: Option<&'static str>,
}

/// The time of the original over that of a way: more than 1 is faster.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Speed {
    pub ratio: f64,
    pub before: f64,
    pub after: f64,
}

impl Speed {
    /// This one against another, both measured against one original.
    pub fn over(&self, other: &Speed) -> Speed {
        Speed {
            ratio: self.ratio / other.ratio,
            before: other.after,
            after: self.after,
        }
    }
}

/// Throughput and latency, for each length.
pub(super) type Speeds = Vec<Speed>;

/// The shapes of the timings, as a report names them.
pub(super) fn shapes(found: &Found, lengths: &[usize]) -> Vec<String> {
    let both = ["one after another", "each needing the last"];
    let slices = found.params.iter().any(|(_, ty)| ty.slice);
    lengths
        .iter()
        .take(if slices { lengths.len() } else { 1 })
        .flat_map(|n| {
            both.map(|shape| match slices {
                true => format!("{n} long, {shape}"),
                false => shape.to_string(),
            })
        })
        .collect()
}

pub(super) struct Measured {
    pub inputs: u64,
    /// For some input the original gives a number without overflow checks
    /// and the new body panics.
    pub wraps: bool,
    /// For a new order: how far it is from the old one, and both results.
    pub farthest: Option<String>,
    /// The original against a copy of itself.
    pub noise: Vec<Speeds>,
    pub ways: Vec<Vec<Speeds>>,
}

/// A folder that is removed when it is no longer used.
pub(super) struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Result<Folder, String> {
        crate::temp::folder("replace").map(Folder)
    }

    fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let path = self.0.join(name);
        std::fs::write(&path, text).map_err(why_at("write", &path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn run(job: &Job) -> Result<Measured, String> {
    let dir = Folder::new()?;
    let mut mods = vec!["original".to_string(), "again".to_string()];
    there(job, &dir)?;
    dir.write("original.rs", &open(job, job.original))?;
    dir.write("again.rs", &open(job, job.original))?;
    for (k, text) in job.candidates.iter().enumerate() {
        dir.write(&format!("way{k}.rs"), &open(job, text))?;
        mods.push(format!("way{k}"));
    }
    dir.write("main.rs", &program(job, &mods))?;
    dir.write("spec.txt", &job.spec)?;
    // One build has the overflow checks, so that an original that wraps
    // in a release build is seen to panic; the other is what is timed.
    let (checked, plain) = std::thread::scope(|s| {
        let checked = s.spawn(|| build(&dir.0, job.edition, "checked", "on"));
        let plain = build(&dir.0, job.edition, "plain", "off");
        (
            checked.join().unwrap_or_else(|_| Err("rustc".into())),
            plain,
        )
    });
    let (checked, plain) = (checked?, plain?);
    let spec = dir.0.join("spec.txt").display().to_string();
    let (mut inputs, mut farthest, mut wraps) = (0, None, false);
    // Both builds are given the same inputs, which count once.
    for (exe, args) in [(&checked, ["check", &spec]), (&plain, ["loose", &spec])] {
        let said = start(exe, &args)?;
        let mut words = said.strip_prefix("ok ").unwrap_or("").split_whitespace();
        let count = words.next().and_then(|n| n.parse::<u64>().ok());
        inputs = inputs.max(count.ok_or_else(|| wrong(&said))?);
        let mut words: Vec<&str> = words.collect();
        let all = words.len();
        words.retain(|w| *w != "wraps");
        wraps |= words.len() < all;
        if let [far, before, after] = words[..] {
            farthest = Some(format!("{far} of it: {after}, was {before}"));
        }
    }
    let mut got = Measured {
        inputs,
        wraps,
        farthest,
        noise: Vec::new(),
        ways: vec![Vec::new(); job.candidates.len()],
    };
    for _ in 0..STARTS {
        let said = start(&plain, &["time"])?;
        let mut speeds = read_times(
            &said,
            job.candidates.len() + 1,
            shapes(job.found, job.lengths).len(),
        )
        .ok_or_else(|| wrong(&said))?;
        got.noise.push(speeds.remove(0));
        for (all, now) in got.ways.iter_mut().zip(speeds) {
            all.push(now);
        }
    }
    Ok(got)
}

/// What a program that did not agree says, without its first words.
fn wrong(said: &str) -> String {
    if let Some(text) = said.strip_prefix("stop ") {
        return text.trim().to_string();
    }
    let text = said
        .trim()
        .splitn(3, ' ')
        .nth(2)
        .unwrap_or("the comparison did not finish");
    format!("not the same function: {text}")
}

fn read_times(said: &str, ways: usize, shapes: usize) -> Option<Vec<Speeds>> {
    let mut all = vec![vec![Speed::default(); shapes]; ways];
    let mut lines = 0;
    for line in said.lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let [_, way, shape, rest @ ..] = &w[..] else {
            return None;
        };
        let n: Vec<f64> = rest.iter().filter_map(|w| w.parse().ok()).collect();
        let [ratio, before, after] = n[..] else {
            return None;
        };
        let way: usize = way.parse().ok()?;
        *all.get_mut(way)?.get_mut(shape.parse::<usize>().ok()?)? = Speed {
            ratio,
            before,
            after,
        };
        lines += 1;
    }
    (lines == shapes * ways).then_some(all)
}

/// Whether the function is compiled at all: under a `cfg` that does not hold
/// another of its name would be compared.
fn there(job: &Job, dir: &Folder) -> Result<(), String> {
    const SEEN: &str = "ruchy replace looks for this";
    if !job.found.cfg {
        return Ok(());
    }
    let (before, after) = (job.found.body.start, job.found.body.end);
    let body = format!(" compile_error!({SEEN:?}) ");
    let text = format!(
        "{}{body}{}",
        &job.original[..before],
        &job.original[after..]
    );
    dir.write("there.rs", &text)?;
    let done = Command::new("rustc")
        // As `build` does it: `debug_assertions` is one that would differ.
        .args(["--crate-type", "lib", "--emit", "metadata"])
        .args(["-C", "opt-level=3", "--edition", job.edition])
        .arg("-o")
        .arg(dir.0.join("there"))
        .arg(dir.0.join("there.rs"))
        .output()
        .map_err(why("start rustc"))?;
    match String::from_utf8_lossy(&done.stderr).contains(SEEN) {
        true => Ok(()),
        false => Err(format!(
            "`{}` is under a `cfg` that does not hold here, so nothing would be compared",
            job.name
        )),
    }
}

fn build(dir: &Path, edition: &str, name: &str, overflow: &str) -> Result<PathBuf, String> {
    let exe = dir.join(name);
    let done = Command::new("rustc")
        .args([
            "-C",
            "opt-level=3",
            "--edition",
            edition,
            "--cap-lints",
            "allow",
        ])
        .args([
            "-C",
            &format!("overflow-checks={overflow}"),
            "--crate-name",
            name,
            "-o",
        ])
        .arg(&exe)
        .arg(dir.join("main.rs"))
        .output()
        .map_err(why("start rustc"))?;
    if done.status.success() {
        return Ok(exe);
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let first: Vec<&str> = said.lines().take(12).collect();
    Err(format!(
        "the file does not compile by itself (one that uses the rest of its crate does not):\n{}",
        first.join("\n")
    ))
}

/// Runs a program to its end, or stops it.
fn start(exe: &Path, args: &[&str]) -> Result<String, String> {
    let say = |e: std::io::Error| format!("run {}: {e}", exe.display());
    let mut child = Command::new(exe)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(say)?;
    let began = Instant::now();
    while child.try_wait().map_err(say)?.is_none() {
        if began.elapsed() > LIMIT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "stopped after {} seconds: give smaller inputs with --range",
                LIMIT.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let done = child.wait_with_output().map_err(say)?;
    if !done.status.success() {
        return Err(format!("the comparison ended with {}", done.status));
    }
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
}

/// A copy of the file with a way in from outside.
fn open(job: &Job, text: &str) -> String {
    let (params, ret) = (&job.found.params, job.found.ret.text());
    let given: Vec<String> = params
        .iter()
        .enumerate()
        .map(|(k, (_, ty))| format!("a{k}: {}", ty.text()))
        .collect();
    let names: Vec<String> = (0..params.len()).map(|k| format!("a{k}")).collect();
    let call = if job.found.direct { "" } else { "unsafe " };
    format!(
        "{text}\n#[inline]\npub fn ruchy_replace_call({}) -> {ret} {{ {call}{{ {}({}) }} }}\n",
        given.join(", "),
        job.name,
        names.join(", ")
    )
}

/// Whether two vector parameters have one size.
pub(super) fn alike(func: &Func) -> bool {
    let sizes: Vec<String> = lengths(func).into_iter().flatten().collect();
    (1..sizes.len()).any(|k| sizes[..k].contains(&sizes[k]))
}

/// The length of each vector parameter: those of one size share one.
fn lengths(func: &Func) -> Vec<Option<String>> {
    let size = |(k, reg): (usize, &u32)| match &func.regs[*reg as usize] {
        Ty::Vec(_, Size::Param(name)) => Some(format!("n_{name}")),
        Ty::Vec(_, Size::Const(n)) => Some(n.to_string()),
        Ty::Vec(..) => Some(format!("m{k}")),
        _ => None,
    };
    func.params.iter().enumerate().map(size).collect()
}

/// `let n_x = LENGTH;` for each length with a name, and the parameters.
fn generator(job: &Job, length: &str, item: &str) -> String {
    let lengths = lengths(job.func);
    let mut names: Set<&str> = lengths.iter().flatten().map(String::as_str).collect();
    names.retain(|n| !n.starts_with(|c: char| c.is_ascii_digit()));
    let lets: String = names
        .iter()
        .map(|n| format!("let {n} = {length}; "))
        .collect();
    let mut out = String::new();
    for ((_, ty), n) in job.found.params.iter().zip(&lengths) {
        let one = item.replace('T', ty.item);
        let _ = match n {
            Some(n) => write!(out, "vec_of({n}, || {one}), "),
            None => write!(out, "{one}, "),
        };
    }
    format!("{lets}({out})")
}

fn program(job: &Job, mods: &[String]) -> String {
    let params = &job.found.params;
    let slices = params.iter().any(|(_, ty)| ty.slice);
    let (lo, hi) = job.range.unwrap_or((-4.0, 4.0));
    let (least, most) = job.range.unwrap_or((-1000.0, 1000.0));
    let mut out = String::new();
    for name in mods {
        let _ = writeln!(out, "#[path = \"{name}.rs\"]\nmod {name};");
    }
    let held: String = params.iter().map(|(_, ty)| held(ty)).collect();
    let _ = writeln!(
        out,
        "type In = ({held});\ntype Out = {};",
        job.found.ret.item
    );
    let given: Vec<String> = params
        .iter()
        .enumerate()
        .map(|(k, (_, ty))| format!("{}$i.{k}", if ty.slice { "&" } else { "" }))
        .collect();
    let _ = writeln!(
        out,
        "macro_rules! CALL {{ ($m:ident, $i:ident) => {{ $m::ruchy_replace_call({}) }}; }}",
        given.join(", ")
    );
    let ways: String = mods.iter().map(|m| format!("way!({m}), ")).collect();
    let _ = writeln!(out, "macro_rules! WAYS {{ () => {{ vec![{ways}] }}; }}");
    let mut tried = vec![0, 1, 2, 3, 5, 8, 17, 33, 100];
    tried.extend(job.turning);
    let some = format!("{tried:?}[r.below({})]", tried.len());
    let mut any = generator(job, &some, "<T>::pick(r)");
    let mut usual = generator(job, "n", "<T>::usual(r)");
    if let Some(text) = job.usual {
        usual = text.to_string();
        any = format!("if r.next() & 1 == 0 {{ let n = {some}; return usual(r, n); }}\n{any}");
    }
    let _ = writeln!(out, "fn any(r: &mut Rng) -> In {{ {any} }}");
    let _ = writeln!(out, "fn usual(r: &mut Rng, n: usize) -> In {{ {usual} }}");
    out += &edges(params);
    let reads: String = params
        .iter()
        .enumerate()
        .map(|(k, (_, ty))| format!("{}(w[{k}]), ", if ty.slice { "words" } else { "word" }))
        .collect();
    let _ = writeln!(out, "fn read(w: &[&str]) -> In {{ ({reads}) }}");
    // A function of one `f32` is compared on every one there is.
    let every = matches!(
        params[..],
        [(
            _,
            RustTy {
                item: "f32",
                slice: false
            }
        )]
    );
    let all = if every {
        "for b in ($t as u64..1 << 32).step_by($n) { if $look(&(f32::from_bits(b as u32),)) { break; } }"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "macro_rules! ALL {{ ($look:ident, $t:ident, $n:ident) => {{ {all} }}; }}\nconst EVERY: bool = {every};"
    );
    out += &features(job.found);
    let long = if slices {
        far(&job.numbers, job.lengths)
    } else {
        vec![]
    };
    let _ = writeln!(
        out,
        "const NEW_ORDER: bool = {};\nconst LENGTHS: &[usize] = &{:?};\nconst FAR: &[usize] = &{long:?};",
        job.new_order,
        if slices { job.lengths } else { &[0] }
    );
    let bytes: String = params
        .iter()
        .filter(|(_, ty)| ty.slice)
        .map(|(_, ty)| format!(" + std::mem::size_of::<{}>()", ty.item))
        .collect();
    let _ = writeln!(
        out,
        "/// What one more element of each slice takes.\nconst BYTES: usize = 0{bytes};"
    );
    let samples = if slices { SAMPLES / 20 } else { SAMPLES };
    let cases = if slices { 16 } else { 1024 };
    let _ = writeln!(
        out,
        "const LO: f64 = {lo:?};\nconst HI: f64 = {hi:?};\nconst LEAST: f64 = {least:?};\nconst MOST: f64 = {most:?};\nconst WHOLE_ANY: bool = {};\nconst SAMPLES: usize = {samples};\nconst CASES: usize = {cases};\nconst ROUNDS: usize = {ROUNDS};",
        job.range.is_none()
    );
    // The macros above are used below, so they come first.
    out + &numbers("EDGE", MANY, job) + &numbers("FEW", FEW, job) + HARNESS
}

/// How many numbers of the source are tried, each with its neighbours: in
/// every pair of parameters, and in every three of them.
pub(super) const MANY: usize = 100;
pub(super) const FEW: usize = 12;

/// Each of these once, the least first.
pub(super) fn in_order<T: Ord>(all: impl IntoIterator<Item = T>) -> Vec<T> {
    Set::from_iter(all).into_iter().collect()
}

/// The lengths around the whole numbers of the source, where a loop over
/// a part of a slice ends.
pub(super) fn turning(numbers: &[f64]) -> Vec<usize> {
    let whole = numbers
        .iter()
        .filter(|n| n.fract() == 0.0 && (4.0..=5000.0).contains(*n));
    let near = whole.take(FEW).flat_map(|n| {
        [
            *n as usize - 1,
            *n as usize,
            *n as usize + 1,
            2 * *n as usize + 3,
        ]
    });
    in_order(near)
}

/// The lengths that are timed, and those around greater whole numbers of
/// the source: a few inputs of each are compared.
fn far(numbers: &[f64], timed: &[usize]) -> Vec<usize> {
    let whole = numbers
        .iter()
        .filter(|n| n.fract() == 0.0 && **n > 5000.0 && **n <= 65_536.0);
    let near = whole
        .take(FEW)
        .flat_map(|n| [*n as usize - 1, *n as usize, *n as usize + 1]);
    in_order(near.chain(timed.iter().copied()))
}

/// Whether the machine has the features of the function.
fn features(found: &Found) -> String {
    let mut out = String::new();
    for (arch, name) in [
        ("x86_64", "is_x86_feature_detected"),
        ("aarch64", "is_aarch64_feature_detected"),
    ] {
        let mut all = String::from("true");
        for feature in &found.features {
            let _ = write!(all, " && std::arch::{name}!({feature:?})");
        }
        let _ = writeln!(
            out,
            "#[cfg(target_arch = {arch:?})]\nfn has_features() -> bool {{ {all} }}"
        );
    }
    let _ = writeln!(
        out,
        "#[cfg(not(any(target_arch = \"x86_64\", target_arch = \"aarch64\")))]\nfn has_features() -> bool {{ {} }}",
        found.features.is_empty()
    );
    out
}

fn held(ty: &RustTy) -> String {
    if ty.slice {
        format!("Vec<{}>, ", ty.item)
    } else {
        format!("{}, ", ty.item)
    }
}

/// Every edge with every other, for up to three numbers.
fn edges(params: &[(String, RustTy)]) -> String {
    let mut out = String::from("fn edges() -> Vec<In> { let mut all = Vec::new(); ");
    if params.len() <= 3 && params.iter().all(|(_, ty)| !ty.slice) {
        let all = if params.len() < 3 { "edges" } else { "few" };
        for (k, (_, ty)) in params.iter().enumerate() {
            let _ = write!(out, "for a{k} in <{}>::{all}() {{ ", ty.item);
        }
        let given: String = (0..params.len()).map(|k| format!("*a{k}, ")).collect();
        let _ = write!(out, "all.push(({given})); {}", "} ".repeat(params.len()));
    }
    out + "all }\n"
}

/// The values where functions turn: zeros, limits, and each number of the
/// source with its neighbours.
pub(super) fn turns(numbers: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0, 1.0, 0.5, 2.0, 1.0e-300, 1.0e300, 5.0e-324];
    out.extend([
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::EPSILON,
        f64::INFINITY,
        f64::NAN,
    ]);
    for n in numbers {
        out.extend([*n, n.next_up(), n.next_down()]);
    }
    let minus: Vec<f64> = out.iter().map(|x| -x).collect();
    out.extend(minus);
    let mut seen = std::collections::HashSet::new();
    out.retain(|x| seen.insert(x.to_bits()));
    out
}

impl Job<'_> {
    /// `most` of the whole numbers, and of those written as `1024.0`.
    fn wholes(&self, most: usize) -> impl Iterator<Item = i128> + '_ {
        let floats = self.numbers.iter().take(most);
        let floats = floats.filter(|n| n.fract() == 0.0 && n.abs() < 1.0e20);
        let whole = self.whole.iter().copied().take(most);
        whole.chain(floats.map(|n| *n as i128))
    }

    /// Whether `n` is in the range asked for. As a float a large one would
    /// pass for its neighbour.
    fn near(&self, n: i128) -> bool {
        let of = |(lo, hi): (f64, f64)| lo.ceil() as i128 <= n && n <= hi.floor() as i128;
        self.range.is_none_or(of)
    }
}

fn numbers(name: &str, most: usize, job: &Job) -> String {
    let (numbers, range) = (&job.numbers[..job.numbers.len().min(most)], job.range);
    let all = turns(numbers);
    let list = |ty: &str, items: Vec<String>| {
        let of = ty.to_uppercase();
        format!("const {name}_{of}: &[{ty}] = &[{}];\n", items.join(", "))
    };
    let wide = |x: &f64| format!("f64::from_bits({:#x})", x.to_bits());
    let mut narrow: Vec<u32> = all.iter().map(|x| (*x as f32).to_bits()).collect();
    for n in numbers.iter().map(|n| *n as f32) {
        narrow.extend([n.next_up(), n.next_down(), -n.next_up(), -n.next_down()].map(f32::to_bits));
    }
    narrow.extend([f32::MAX, f32::MIN, f32::MIN_POSITIVE, f32::EPSILON].map(f32::to_bits));
    let narrow = in_order(narrow);
    let near = |n: i128| job.near(n);
    let mut whole: Vec<i128> = vec![-2, -1, 0, 1, 2, 3, 7, 64, 1 << 32, 1 << 53];
    whole.extend([i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX].map(i128::from));
    whole.extend([u64::MAX - 1, u64::MAX, 1 << 63].map(i128::from));
    for n in job.wholes(most) {
        // A `-` before a number is not a part of it.
        whole.extend([-1, 0, 1].map(|d| n.saturating_add(d)));
        whole.extend([-1, 0, 1].map(|d| n.saturating_neg().saturating_add(d)));
    }
    let low = range.map_or(0.0, |(lo, _)| lo.ceil());
    whole.push(low as i128);
    whole.retain(|n| near(*n));
    let whole = in_order(whole);
    // Of a range without a number of the type, the nearest.
    let of = |fits: fn(i128) -> bool, nearest: String| {
        let all = whole.iter().filter(|n| fits(**n)).map(i128::to_string);
        let all: Vec<String> = all.collect();
        if all.is_empty() {
            vec![nearest]
        } else {
            all
        }
    };
    let signed = of(|n| i64::try_from(n).is_ok(), (low as i64).to_string());
    let plus = of(|n| u64::try_from(n).is_ok(), (low as u64).to_string());
    list("f64", all.iter().map(wide).collect())
        + &list(
            "f32",
            narrow
                .iter()
                .map(|b| format!("f32::from_bits({b:#x})"))
                .collect(),
        )
        + &list("i64", signed)
        + &list("u64", plus)
        + &small(name, most, job)
}

/// The same for the smaller types: around the zero and the 1 of a text, and
/// the limits, too.
fn small(name: &str, most: usize, job: &Job) -> String {
    let around: Vec<u64> = job
        .wholes(most)
        .flat_map(|n| [-1, 0, 1].map(|d| n.saturating_add(d)))
        .filter_map(|n| u64::try_from(n).ok())
        .filter(|n| job.near((*n).into()))
        .collect();
    let low = job.range.map_or(0.0, |(lo, _)| lo.ceil().max(0.0));
    let list = |(ty, most): (&str, u64)| {
        let mut all = vec![0, 1, 2, 47, 48, most / 2, most / 2 + 1, most - 1, most];
        if let Some((_, hi)) = job.range {
            for bound in [low, hi.floor().max(0.0)] {
                if bound <= most as f64 {
                    all.push(bound as u64);
                }
            }
        }
        all.extend(around.iter().filter(|n| **n <= most));
        all.retain(|n| job.near((*n).into()));
        let mut all = in_order(all);
        if all.is_empty() {
            all.push((low as u64).min(most));
        }
        format!("const {name}_{}: &[{ty}] = &{all:?};\n", ty.to_uppercase())
    };
    let types = [
        ("u8", u8::MAX.into()),
        ("u16", u16::MAX.into()),
        ("u32", u32::MAX.into()),
        ("usize", u64::MAX),
    ];
    types.into_iter().map(list).collect()
}
