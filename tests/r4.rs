//! The R4 benchmark set of `bench/r4/`: the Rust `ruchy transpile`
//! writes against hand-written safe Rust. The set is frozen: see
//! `tests/suite/frozen.rs`. The measurement is run by hand:
//! `cargo test --release --test r4 -- --ignored --nocapture`, with
//! `RUCHY_LEAN` set for the Rust without the proven checks.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// How many times each side of a program is run: the median counts.
const RUNS: usize = 10;
/// R4, track 1: no program slower than this, as reference time over
/// the time of the Rust written by `transpile`.
const FLOOR: f64 = 0.97;
/// R4, track 1: the geometric mean over the set is at least this, by
/// the owner's ruling of 2026-12-19 (decision 25 of the spec). It was
/// 1.05.
const TARGET: f64 = 0.996;
/// No verdict where the 1-minute load at the start is this or more.
const LOAD: f64 = 1.0;
/// R4, track 2: the geometric mean over the set is at least this.
const TARGET_2: f64 = 1.02;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("bench/r4")
}

/// The files of one kind in a directory, in order, each with the name of
/// its program: what stands before the first dot.
fn files(dir: &Path, kind: &str) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).expect("the set") {
        let path = entry.expect("an entry").path();
        let file = path.file_name().and_then(|f| f.to_str()).expect("a name");
        if path.extension().is_some_and(|e| e == kind) {
            let name = file.split('.').next().expect("a name").to_string();
            found.push((name, path));
        }
    }
    found.sort();
    found
}

/// The names of the programs, in order.
fn names() -> Vec<String> {
    let of = files(&dir(), "ruchy").into_iter();
    let mut names: Vec<String> = of.map(|(name, _)| name).collect();
    names.dedup();
    names
}

/// The files of a program in one directory: `NAME.rs` or `NAME.ruchy`, and
/// any `NAME.OTHER.rs` or `NAME.OTHER.ruchy`, which does the same in another
/// way.
fn forms(dir: &Path, name: &str, kind: &str) -> Vec<PathBuf> {
    let of = files(dir, kind).into_iter().filter(|(n, _)| n == name);
    of.map(|(_, path)| path).collect()
}

/// The references of a program in one directory.
fn references(dir: &Path, name: &str) -> Vec<PathBuf> {
    forms(dir, name, "rs")
}

#[test]
fn the_set_is_these_programs_each_with_a_safe_reference() {
    assert_eq!(
        names(),
        [
            "dot-large",
            "dot-small",
            "fixed-large",
            "fixed-small",
            "gather-large",
            "gather-small",
            "parse-large",
            "parse-small",
            "pipeline-large",
            "pipeline-small",
            "stencil-large",
            "stencil-small"
        ]
    );
    let track2 = dir().join("track2");
    for name in names() {
        let std_only = references(&dir(), &name);
        assert!(!std_only.is_empty(), "{name}");
        let calls = references(&track2, &name);
        for path in std_only.iter().chain(&calls) {
            let reference = std::fs::read_to_string(path).expect("a reference");
            assert!(!reference.contains("unsafe"), "{}", path.display());
            assert!(!reference.contains("extern"), "{}", path.display());
            let aprender = reference.contains("trueno_solve::");
            assert_eq!(aprender, calls.contains(path), "{}", path.display());
        }
    }
}

/// Each program is one `transpile` accepts. Without Lean the Rust has
/// every check and no `unsafe`.
#[test]
fn each_program_is_written_as_rust() {
    for (_, path) in files(&dir(), "ruchy") {
        let name = binary(&path);
        let src = std::fs::read_to_string(&path).expect("a program");
        let parsed = ruchy::parse::parse(&src).unwrap_or_else(|e| panic!("{name}: {e}"));
        let checked = ruchy::check::check(&parsed).unwrap_or_else(|e| panic!("{name}: {e}"));
        let module = ruchy::lower::lower(&checked);
        module.verify().unwrap_or_else(|e| panic!("{name}: {e}"));
        let rust = ruchy::rust::emit(&module, &name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!rust.contains("unsafe {"), "{name}");
    }
}

fn built(rustc: &str, source: &Path, program: &Path) {
    let out = Command::new(rustc)
        .args(["-O", "--edition", "2021", "--crate-name", "program", "-o"])
        .arg(program)
        .arg(source)
        .output()
        .expect("rustc");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}: {errors}", source.display());
}

/// The core both sides run on: the last of the fastest. A host may mix
/// fast and slow cores, and a run then takes as long as the core it
/// lands on. `None` where Linux does not say, or without `taskset`.
fn core() -> Option<String> {
    let max = |cpu: &usize| -> Option<u64> {
        let file = format!("/sys/devices/system/cpu/cpu{cpu}/cpufreq/cpuinfo_max_freq");
        std::fs::read_to_string(file).ok()?.trim().parse().ok()
    };
    let cores = std::thread::available_parallelism().ok()?.get();
    let core = (0..cores).filter(|c| max(c).is_some()).max_by_key(max)?;
    let core = core.to_string();
    let tried = Command::new("taskset").args(["-c", &core, "true"]).status();
    tried.is_ok_and(|s| s.success()).then_some(core)
}

/// What a program prints and how long it ran, in seconds.
fn ran(program: &Path, core: Option<&str>) -> (String, f64) {
    let mut command = Command::new(program);
    if let Some(core) = core {
        command = Command::new("taskset");
        command.args(["-c", core]).arg(program);
    }
    let start = Instant::now();
    let out = command.output().expect("a run");
    let took = start.elapsed().as_secs_f64();
    assert!(out.status.success(), "{}", program.display());
    (String::from_utf8_lossy(&out.stdout).to_string(), took)
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    let mid = times.len() / 2;
    (times[mid - 1] + times[mid]) / 2.0
}

/// Builds the references that call aprender, against the release of it
/// that ruchy itself is built with. Gives the directory of the programs.
fn built_with_aprender(tmp: &Path, sources: &[PathBuf]) -> PathBuf {
    let dir = tmp.join("track2");
    std::fs::create_dir_all(dir.join("src/bin")).expect("a directory");
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let manifest = manifest.expect("the manifest");
    let mut lines = manifest.lines();
    let solve = lines.find(|l| l.starts_with("aprender-solve = "));
    let package = "[package]\nname = \"track2\"\nversion = \"0.0.0\"\nedition = \"2021\"\n";
    let solve = solve.expect("the pinned release");
    let text = format!("{package}\n[dependencies]\n{solve}\n\n[workspace]\n");
    std::fs::write(dir.join("Cargo.toml"), text).expect("a file");
    for source in sources {
        let to = dir.join("src/bin").join(binary(source) + ".rs");
        std::fs::copy(source, to).expect("a copy");
    }
    // As `rustc -O`: the release profile, here with nothing changed. Both
    // are `opt-level=3` (`rustc -O` was 2 before Rust 1.87).
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(cargo)
        .args(["build", "--release", "--offline", "--quiet", "--target-dir"])
        .arg(dir.join("target"))
        .current_dir(&dir)
        .status();
    assert!(status.expect("cargo").success(), "the track 2 references");
    dir.join("target/release")
}

/// The name of the program a file is built to.
fn binary(source: &Path) -> String {
    let stem = source.file_stem().and_then(|s| s.to_str());
    stem.expect("a name").replace('.', "-")
}

/// A reference in the table: its program, and its directory if it is not
/// one of track 1.
fn shown(track: usize, program: &Path) -> String {
    let file = program.file_name().and_then(|f| f.to_str());
    let place = if track == 2 { "track2/" } else { "" };
    format!("{place}{}", file.expect("a name"))
}

/// The figures of one track, and why it is not met, if it is not.
fn judged(track: u32, ratios: &[f64], target: f64) -> Option<String> {
    let logs: f64 = ratios.iter().map(|r| r.ln()).sum();
    let mean = (logs / ratios.len() as f64).exp();
    let worst = ratios.iter().copied().fold(f64::MAX, f64::min);
    println!(
        "# track {track}: geometric mean {mean:.3} (target {target}), worst {worst:.3} (floor {FLOOR})"
    );
    (mean < target || worst < FLOOR).then(|| format!("track {track} is not met"))
}

fn load() -> String {
    let all = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    all.split(' ').next().unwrap_or_default().to_string()
}

/// Fails unless R4 holds over this set, on both tracks, on a quiet
/// host. The fastest form of each side counts: of the references, on track
/// 1 those with only `std`, on track 2 all. Prints a table with
/// tabs, to be kept in `bench/r4/results/`.
#[test]
#[ignore = "a measurement"]
fn the_rust_of_transpile_against_the_references() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let tmp = std::env::temp_dir().join(format!("ruchy-r4-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("a directory");
    let lean = std::env::var_os("RUCHY_LEAN").is_some();
    let core = core();
    let core = core.as_deref();
    let track2 = dir().join("track2");
    let calls: Vec<PathBuf> = names()
        .iter()
        .flat_map(|name| references(&track2, name))
        .collect();
    let with_aprender = built_with_aprender(&tmp, &calls);
    let mut programs = Vec::new();
    for name in names() {
        // The emitted Rust first, then the references of each track.
        let mut sides = Vec::new();
        for source in forms(&dir(), &name, "ruchy") {
            let wrote = Command::new(env!("CARGO_BIN_EXE_ruchy"))
                .arg("transpile")
                .arg(&source)
                .output()
                .expect("transpile");
            assert!(wrote.status.success(), "{}: transpile", source.display());
            let program = tmp.join(binary(&source) + "-emitted");
            let emitted = program.with_extension("rs");
            std::fs::write(&emitted, &wrote.stdout).expect("a file");
            built(&rustc, &emitted, &program);
            sides.push((0, program));
        }
        for reference in references(&dir(), &name) {
            let program = tmp.join(binary(&reference));
            built(&rustc, &reference, &program);
            sides.push((1, program));
        }
        for reference in references(&track2, &name) {
            sides.push((2, with_aprender.join(binary(&reference))));
        }
        programs.push((name, sides));
    }
    // After the builds, which are load themselves: see the wait below.
    let arch = std::env::consts::ARCH;
    let on = core.unwrap_or("none");
    let before = settled();
    println!("# {arch}, core {on}, proven checks left out: {lean}, median of {RUNS} runs");
    println!("# load at start: {before}");
    println!("track\tprogram\treference\temitted\treference s\temitted s\tratio");
    let mut ratios = [Vec::new(), Vec::new()];
    for (name, sides) in &programs {
        let mut times = vec![Vec::new(); sides.len()];
        let printed = ran(&sides[0].1, core).0;
        // Once before the clock counts: the first start of a file is slow.
        for (_, program) in sides {
            ran(program, core);
        }
        for _ in 0..RUNS {
            for ((_, program), times) in sides.iter().zip(&mut times) {
                let (text, took) = ran(program, core);
                assert_eq!(text, printed, "{}: another result", program.display());
                times.push(took);
            }
        }
        let times: Vec<f64> = times.into_iter().map(median).collect();
        for ((track, program), time) in sides.iter().zip(&times) {
            println!("# {} {time:.4}", shown(*track, program));
        }
        let fastest = |of: &dyn Fn(usize) -> bool| {
            let some = (0..sides.len()).filter(|i| of(sides[*i].0));
            let best = some.min_by(|a, b| times[*a].total_cmp(&times[*b]));
            let best = best.expect("a program");
            (shown(sides[best].0, &sides[best].1), times[best])
        };
        let (emitted, e) = fastest(&|t| t == 0);
        for track in [1, 2] {
            let (reference, r) = fastest(&|t| t > 0 && t <= track);
            let ratio = r / e;
            println!("{track}\t{name}\t{reference}\t{emitted}\t{r:.4}\t{e:.4}\t{ratio:.3}");
            ratios[track - 1].push(ratio);
        }
    }
    let failed = [
        judged(1, &ratios[0], TARGET),
        judged(2, &ratios[1], TARGET_2),
    ];
    std::fs::remove_dir_all(&tmp).expect("removed");
    let quiet = before.parse::<f64>().is_ok_and(|l| l < LOAD);
    assert!(
        quiet && core.is_some(),
        "no verdict: it needs a load under {LOAD} at the start (was {before}) and one fixed core ({on})"
    );
    let failed: Vec<String> = failed.into_iter().flatten().collect();
    assert!(failed.is_empty(), "{}", failed.join(", "));
}

/// The load once the builds of this test have left it, or after two
/// minutes, whichever is first.
fn settled() -> String {
    for _ in 0..24 {
        if load().parse::<f64>().is_ok_and(|l| l < LOAD) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    load()
}

/// `zeros` of the emitted Rust, where address space is short: a vector
/// that fits is made although the probe for zeroed pages does not fit,
/// and one that does not fit is a fault, not an abort.
#[test]
#[cfg(target_os = "linux")]
fn zeros_with_little_memory() {
    let tmp = std::env::temp_dir().join(format!("ruchy-zeros-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("a directory");
    // 24 MiB of address space: the probe asks for more than 32 MiB.
    for (n, limit, status, printed) in [
        (1_000_000, "24576", 0, "1.5\n"),
        (8_000_000, "24576", 3, ""),
        (1_000_000, "unlimited", 0, "1.5\n"),
    ] {
        let last = n - 1;
        let src = format!(
            "def main : f64 :=\n  let mut a := zeros {n}\n  a[{last}] := 1.5\n  a[0] + a[{last}]\n"
        );
        let checked = ruchy::check::check(&ruchy::parse::parse(&src).expect("parse"));
        let module = ruchy::lower::lower(&checked.expect("check"));
        let rust = ruchy::rust::emit(&module, "zeros.ruchy").expect("emit");
        let (source, program) = (tmp.join("zeros.rs"), tmp.join("zeros"));
        std::fs::write(&source, rust).expect("a file");
        built("rustc", &source, &program);
        let out = Command::new("sh")
            .arg("-c")
            .arg(format!("ulimit -v {limit} && exec \"$0\""))
            .arg(&program)
            .output()
            .expect("a run");
        let errors = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(status), "{n} {limit}: {errors}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), printed, "{n} {limit}");
        let fault = errors.contains("a vector is too large to allocate");
        assert_eq!(fault, status == 3, "{n} {limit}: {errors}");
    }
    std::fs::remove_dir_all(&tmp).expect("removed");
}
