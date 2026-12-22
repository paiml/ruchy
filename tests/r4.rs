//! The R4 benchmark set of `bench/r4/`: the Rust `ruchy transpile`
//! writes against hand-written safe Rust. The set is not complete: see
//! its README. The measurement is run by hand:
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

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("bench/r4")
}

/// The names of the programs, in order.
fn names() -> Vec<String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir()).expect("the set") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "ruchy") {
            let stem = path.file_stem().and_then(|s| s.to_str());
            names.push(stem.expect("a name").to_string());
        }
    }
    names.sort();
    names
}

#[test]
fn the_set_is_these_programs_each_with_a_safe_reference() {
    assert_eq!(
        names(),
        [
            "dot-large",
            "dot-small",
            "gather-large",
            "gather-small",
            "stencil-large",
            "stencil-small"
        ]
    );
    for name in names() {
        let path = dir().join(format!("{name}.rs"));
        let reference = std::fs::read_to_string(&path).expect("a reference");
        assert!(!reference.contains("unsafe"), "{name}");
        assert!(!reference.contains("extern"), "{name}");
    }
}

/// Each program is one `transpile` accepts. Without Lean the Rust has
/// every check and no `unsafe`.
#[test]
fn each_program_is_written_as_rust() {
    for name in names() {
        let src = std::fs::read_to_string(dir().join(format!("{name}.ruchy"))).expect("a program");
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
        .args(["-O", "--edition", "2021", "-o"])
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

/// Fails unless R4's track 1 figures hold over this set. The set is
/// not the whole benchmark set, so passing here is not R4.
#[test]
#[ignore = "a measurement"]
fn the_rust_of_transpile_against_the_references() {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let tmp = std::env::temp_dir().join(format!("ruchy-r4-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("a directory");
    let lean = std::env::var_os("RUCHY_LEAN").is_some();
    let core = core();
    let core = core.as_deref();
    let on = core.unwrap_or("any");
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    println!("proven checks left out: {lean}; median of {RUNS} runs, seconds");
    println!("core: {on}; load at start: {}", load.trim());
    let (mut logs, mut worst) = (0.0, f64::MAX);
    for name in names() {
        let source = dir().join(format!("{name}.ruchy"));
        let wrote = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg("transpile")
            .arg(&source)
            .output()
            .expect("transpile");
        assert!(wrote.status.success(), "{name}: transpile");
        let emitted = tmp.join(format!("{name}-emitted.rs"));
        std::fs::write(&emitted, &wrote.stdout).expect("a file");
        let (ours, theirs) = (tmp.join(format!("{name}-e")), tmp.join(format!("{name}-r")));
        built(&rustc, &emitted, &ours);
        built(&rustc, &dir().join(format!("{name}.rs")), &theirs);
        assert_eq!(
            ran(&ours, core).0,
            ran(&theirs, core).0,
            "{name}: the two sides differ"
        );
        let (mut emitted, mut reference) = (Vec::new(), Vec::new());
        for _ in 0..RUNS {
            reference.push(ran(&theirs, core).1);
            emitted.push(ran(&ours, core).1);
        }
        let (e, r) = (median(emitted), median(reference));
        let ratio = r / e;
        println!("{name}: reference {r:.3}, emitted {e:.3}, ratio {ratio:.2}");
        logs += ratio.ln();
        worst = worst.min(ratio);
    }
    let mean = (logs / names().len() as f64).exp();
    println!("geometric mean {mean:.3} (target {TARGET}), worst {worst:.2} (floor {FLOOR})");
    std::fs::remove_dir_all(&tmp).expect("removed");
    let load = load.split(' ').next().and_then(|l| l.parse::<f64>().ok());
    let quiet = load.is_some_and(|l| l < LOAD);
    assert!(
        quiet,
        "no verdict: the load at the start is not under {LOAD}"
    );
    assert!(worst >= FLOOR, "a program is under the floor");
    assert!(mean >= TARGET, "the geometric mean is under the target");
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
