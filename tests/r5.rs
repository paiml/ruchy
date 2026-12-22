//! R5 of the specification: how soon `ruchy run` starts, and how fast
//! machine code runs the benchmark set. How fast machine code is made is
//! `the_rate_of_code_generation` in `src/jit/tests.rs`.
//!
//! The measurements are run by hand, on a quiet host and one core:
//! `taskset -c N cargo test --release --test r5 -- --ignored --nocapture --test-threads=1`.

mod common;

use common::{fresh, host, median, names, text, SET};
use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::vm::{run_with, Engine};
use std::process::Command;
use std::time::Instant;

/// How many times each engine runs a program: the median counts.
const RUNS: usize = 5;
/// How many times the first program is started: the median counts.
const STARTS: usize = 50;
/// The geometric mean over the set is at least this many times the
/// speed of the interpreter.
const TIMES: f64 = 3.0;

/// The longest a program of the set may take in machine code, in
/// milliseconds, on this kind of machine: `bench/r5/absolute.tsv`.
fn limit(arch: &str, name: &str) -> Option<f64> {
    let all = include_str!("../bench/r5/absolute.tsv");
    let rows = all.lines().filter(|l| !l.starts_with('#'));
    let mut rows = rows.map(|l| l.split('\t').collect::<Vec<_>>());
    let row = rows.find(|r| r[..2] == [arch, name])?;
    Some(row[2].parse().expect("milliseconds"))
}

#[test]
fn the_set_is_these_programs_each_with_a_safe_reference() {
    assert_eq!(names("ruchy"), SET);
    assert_eq!(names("rs"), SET);
    for name in SET {
        assert!(!text(name, "rs").contains("unsafe"), "{name}");
        let program = parse(&text(name, "ruchy")).unwrap_or_else(|e| panic!("{name}: {e}"));
        check(&program).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// A machine has a limit for each program or for none.
#[test]
fn the_limits_name_every_program() {
    let all = include_str!("../bench/r5/absolute.tsv");
    let rows = all.lines().filter(|l| !l.starts_with('#')).count();
    let mut found = 0;
    for arch in ["aarch64", "x86_64"] {
        let limits: Vec<f64> = SET.iter().filter_map(|n| limit(arch, n)).collect();
        assert!(limits.is_empty() || limits.len() == SET.len(), "{arch}");
        assert!(limits.iter().all(|ms| *ms > 0.0), "{arch}");
        found += limits.len();
    }
    assert_eq!(rows, found);
}

fn timed(src: &str, engine: Engine) -> (String, f64) {
    let module = lower(&check(&parse(src).expect("parse")).expect("check"));
    let mut times = Vec::new();
    let mut value = String::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        value = run_with(&module, &mut Vec::new(), engine).expect("run");
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    (value, median(times))
}

/// Fails unless machine code is fast enough next to the interpreter and
/// within the limit of every program. The last column is what a limit
/// taken from this run would be: a tenth more than it took.
#[test]
#[ignore = "a measurement"]
fn machine_code_is_fast_enough() {
    let host = host();
    println!("program\tinterpreter ms\tmachine code ms\ttimes\tlimit ms\tmeasured + 10%");
    let mut logs = 0.0;
    let mut slow = Vec::new();
    for name in SET {
        let src = text(name, "ruchy");
        let (expected, interpreter) = timed(&src, Engine::Interpreter);
        let (value, jit) = timed(&src, Engine::Jit);
        assert_eq!(value, expected, "{name}");
        let times = interpreter / jit;
        logs += times.ln();
        let limit = limit(std::env::consts::ARCH, name);
        if limit.is_none_or(|ms| jit > ms) {
            slow.push(name);
        }
        let shown = limit.map_or("none".to_string(), |ms| format!("{ms:.2}"));
        println!(
            "{name}\t{interpreter:.2}\t{jit:.2}\t{times:.2}\t{shown}\t{:.2}",
            jit * 1.1
        );
    }
    let mean = (logs / SET.len() as f64).exp();
    println!(
        "# geometric mean {mean:.2} (target {TIMES}), past its limit or without one: {slow:?}"
    );
    host.counts();
    assert!(mean >= TIMES, "{mean:.2} times the interpreter");
    assert!(slow.is_empty(), "{slow:?}");
}

/// From the start of the process to the first byte it prints.
#[test]
#[ignore = "a measurement"]
fn the_first_result_comes_in_under_10_ms() {
    use std::io::Read;
    use std::process::Stdio;
    let host = host();
    let tmp = fresh("r5-first");
    let file = tmp.join("first.ruchy");
    std::fs::write(&file, "def main : Int := 0\n").expect("a file");
    let mut times = Vec::new();
    // The first start reads the program from the disk, and is not counted.
    for turn in 0..=STARTS {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ruchy"));
        command.arg("run").arg(&file).stdout(Stdio::piped());
        let start = Instant::now();
        let mut child = command.spawn().expect("a start");
        let mut out = child.stdout.take().expect("a pipe");
        let mut first = [0];
        out.read_exact(&mut first).expect("a byte");
        let took = start.elapsed().as_secs_f64() * 1e3;
        assert_eq!(first, *b"0");
        assert!(child.wait().expect("an end").success());
        if turn > 0 {
            times.push(took);
        }
    }
    std::fs::remove_dir_all(&tmp).expect("removed");
    let took = median(times);
    println!("first result: {took:.2} ms, median of {STARTS} (target: under 10)");
    host.counts();
    assert!(took < 10.0, "{took:.2} ms");
}
