//! R3 (edit-to-result beats cargo, `ruchy run` never spawns Lean) and
//! R5 hello startup time (< 10 ms).
//!
//! The zero-Lean test runs in every `cargo test`. The timing tests are
//! measurements: run them with
//! `cargo test --release --test r3 -- --ignored --nocapture`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus")
}

fn corpus_names() -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(corpus_dir()).expect("corpus dir") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "ruchy") {
            names.push(path.file_stem().unwrap().to_str().unwrap().to_string());
        }
    }
    names.sort();
    names
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    let mid = times.len() / 2;
    if times.len().is_multiple_of(2) {
        (times[mid - 1] + times[mid]) / 2.0
    } else {
        times[mid]
    }
}

/// R3: `ruchy run` must never spawn Lean even when `RUCHY_LEAN` is set.
#[test]
#[cfg(unix)]
fn ruchy_run_never_spawns_lean() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = std::env::temp_dir().join(format!("ruchy-r3-nolean-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("tmp dir");

    let marker = tmp.join("lean-was-spawned");
    let canary = tmp.join("fake-lean.sh");
    fs::write(
        &canary,
        format!("#!/bin/sh\ntouch '{}'\nexit 99\n", marker.display()),
    )
    .expect("write canary");
    fs::set_permissions(&canary, fs::Permissions::from_mode(0o755)).expect("chmod");

    for name in corpus_names() {
        let src = corpus_dir().join(format!("{name}.ruchy"));
        let want = fs::read_to_string(corpus_dir().join(format!("{name}.out"))).expect("out");
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg("run")
            .arg(&src)
            .env("RUCHY_LEAN", &canary)
            .output()
            .expect("ruchy run");
        assert!(
            out.status.success(),
            "{name}: status {:?}, stderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{name}");
        assert!(!marker.exists(), "{name}: ruchy run spawned Lean!");
    }

    let _ = fs::remove_dir_all(&tmp);
}

/// R5: process start to first result under 10 ms for a hello program
/// (release build, lazy prelude).
#[test]
#[ignore = "a measurement"]
fn hello_starts_in_under_10ms() {
    let tmp = std::env::temp_dir().join(format!("ruchy-r5-hello-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).expect("tmp dir");
    let hello = tmp.join("hello.ruchy");
    fs::write(&hello, "def main : Int := 0\n").expect("write hello");

    // Warm up filesystem cache.
    let warm = Command::new(env!("CARGO_BIN_EXE_ruchy"))
        .arg("run")
        .arg(&hello)
        .output()
        .expect("warm");
    assert!(warm.status.success());

    let mut times = Vec::new();
    for _ in 0..10 {
        let start = Instant::now();
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg("run")
            .arg(&hello)
            .output()
            .expect("run");
        let ms = start.elapsed().as_secs_f64() * 1e3;
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), "0\n");
        times.push(ms);
    }
    let med = median(times);
    println!("R5 hello startup median: {med:.2} ms (target < 10.0 ms)");
    let _ = fs::remove_dir_all(&tmp);
    assert!(med < 10.0, "hello startup {med:.2} ms >= 10 ms");
}

/// Replace the first occurrence of `needle` with `replacement`.
fn edit_literal(text: &str, needle: &str, replacement: &str) -> String {
    assert!(text.contains(needle), "missing literal `{needle}`");
    text.replacen(needle, replacement, 1)
}

fn time_ruchy_edit(file: &Path, base: &str, needle: &str) -> f64 {
    let mut times = Vec::new();
    for i in 0..10u32 {
        let edited = edit_literal(base, needle, &format!("{}", 20 + i));
        fs::write(file, edited).expect("write ruchy");
        let start = Instant::now();
        let out = Command::new(env!("CARGO_BIN_EXE_ruchy"))
            .arg("run")
            .arg(file)
            .output()
            .expect("ruchy run");
        let ms = start.elapsed().as_secs_f64() * 1e3;
        assert!(out.status.success(), "ruchy run failed");
        times.push(ms);
    }
    median(times)
}

fn time_cargo_edit(crate_dir: &Path, base: &str, needle: &str, incremental: bool) -> f64 {
    let main_rs = crate_dir.join("src/main.rs");
    let inc = if incremental { "1" } else { "0" };
    let target_dir = crate_dir.join("target");
    // Warm build first.
    fs::write(&main_rs, base).expect("write rs");
    let warm = Command::new("cargo")
        .args(["build", "--release", "--quiet"])
        .current_dir(crate_dir)
        .env("CARGO_INCREMENTAL", inc)
        .env("CARGO_TARGET_DIR", &target_dir)
        .status()
        .expect("cargo warm");
    assert!(warm.success());

    let bin = target_dir.join("release/bench");
    let mut times = Vec::new();
    for i in 0..10u32 {
        let edited = edit_literal(base, needle, &format!("{}", 20 + i));
        fs::write(&main_rs, edited).expect("write rs");
        let start = Instant::now();
        let build = Command::new("cargo")
            .args(["build", "--release", "--quiet"])
            .current_dir(crate_dir)
            .env("CARGO_INCREMENTAL", inc)
            .env("CARGO_TARGET_DIR", &target_dir)
            .status()
            .expect("cargo build");
        assert!(build.success());
        let run = Command::new(&bin).output().expect("run bin");
        assert!(run.status.success());
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    median(times)
}

/// R3: edit-to-result beats warm `cargo build --release` + run on
/// edit-loop sized programs (reference runs < 100 ms).
#[test]
#[ignore = "a measurement"]
fn edit_to_result_beats_cargo() {
    let tmp = std::env::temp_dir().join(format!("ruchy-r3-edit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(tmp.join("src")).expect("tmp");
    fs::write(
        tmp.join("Cargo.toml"),
        "[package]\nname = \"bench\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("Cargo.toml");

    // Edit-loop sized versions of corpus benchmarks (each reference < 100 ms).
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "calls",
            "def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\n\
             def main : Int := fib 20\n",
            "fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }\n\
             fn main() { println!(\"{}\", fib(std::hint::black_box(20))); }\n",
            "20",
        ),
        (
            "loop",
            "def main : Int :=\n  let mut acc := 0\n  for i in 0..100000 do\n    \
             acc := acc + i * 3 - i / 7 + i % 20\n  acc\n",
            "fn main() {\n  let mut acc: i64 = 0;\n  for i in 0..100_000i64 {\n    \
             acc = acc + i * 3 - i / 7 + i % 20;\n  }\n  println!(\"{acc}\");\n}\n",
            "20",
        ),
        (
            "float",
            "def main : f64 :=\n  let mut x := 0.0\n  let mut i := 0\n  \
             while i < 100000 do\n    x := x * 0.999 + 20.5\n    i := i + 1\n  x\n",
            "fn main() {\n  let mut x = 0.0f64;\n  let mut i = 0i64;\n  \
             while i < 100_000 {\n    x = x * 0.999 + 20.5;\n    i += 1;\n  }\n  \
             println!(\"{x:?}\");\n}\n",
            "20",
        ),
    ];

    let ruchy_file = tmp.join("prog.ruchy");
    for (name, ruchy_src, rust_src, needle) in cases {
        let r_ms = time_ruchy_edit(&ruchy_file, ruchy_src, needle);
        let c0 = time_cargo_edit(&tmp, rust_src, needle, false);
        let c1 = time_cargo_edit(&tmp, rust_src, needle, true);
        let c_ms = c0.min(c1);
        println!(
            "R3 {name}: ruchy {r_ms:.1} ms vs cargo {c_ms:.1} ms (inc=0: {c0:.1}, inc=1: {c1:.1}), {:.1}x faster",
            c_ms / r_ms
        );
        assert!(
            r_ms < c_ms,
            "R3 {name}: ruchy ({r_ms:.1} ms) did not beat cargo ({c_ms:.1} ms)"
        );
    }

    let _ = fs::remove_dir_all(&tmp);
}
