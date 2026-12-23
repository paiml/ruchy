//! R3 of the specification: from an edit to its result, `ruchy run`
//! beats cargo, and it never starts Lean.
//!
//! The test for Lean runs in every `cargo test`. The measurement is run
//! by hand, on a quiet host, where cargo may use every core:
//! `cargo test --release --test r3 -- --ignored --nocapture`.

mod common;

use common::{fresh, host, median, text, SET};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// How many edits are timed: the median counts.
const RUNS: usize = 10;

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

/// What is edited in each program: the number at the end of these words
/// of `main`, in Ruchy and in its reference.
const EDITS: [(&str, &str, &str); 12] = [
    ("calls", "fib 27", "black_box(27"),
    ("cholesky", "0..20000", "0..20_000"),
    ("collatz", "1..20000", "1..20000"),
    ("float", "i < 5000000", "i < 5_000_000"),
    ("fold", "round in 0..1000", "for _ in 0..1000"),
    ("gather", "round in 0..1000", "for _ in 0..1000"),
    ("list", "round in 0..100", "for _ in 0..100"),
    ("loop", "0..5000000", "0..5_000_000"),
    ("matmul", "i % 7", "i % 7"),
    ("record", "0..1000000", "black_box(1_000_000"),
    ("sieve", "count := 0", "count = 0"),
    ("vector", "round in 0..500", "for _ in 0..500"),
];

/// `src`, and `src` with the number after `words` in `main` one larger.
fn edited(src: &str, main: &str, words: &str) -> [String; 2] {
    let from = src.find(main).expect("main");
    let at = from + src[from..].find(words).unwrap_or_else(|| panic!("{words}"));
    let end = at + words.len();
    let digit = |c: char| c.is_ascii_digit() || c == '_';
    let number = at + words.trim_end_matches(digit).len();
    let next = src[number..end].replace('_', "").parse::<u64>();
    let next = next.expect("a number") + 1;
    let after = format!("{}{next}{}", &src[..number], &src[end..]);
    [src.to_string(), after]
}

#[test]
fn an_edit_changes_one_number_of_main() {
    assert_eq!(EDITS.map(|(name, ..)| name), SET);
    for (name, ruchy, rust) in EDITS {
        for (src, main, words) in [
            (text(name, "ruchy"), "def main", ruchy),
            (text(name, "rs"), "fn main", rust),
        ] {
            let [before, after] = edited(&src, main, words);
            let differ = before.lines().zip(after.lines()).filter(|(a, b)| a != b);
            assert_eq!(differ.count(), 1, "{name}: {words}");
            assert_eq!(before.lines().count(), after.lines().count(), "{name}");
        }
    }
}

/// What a command prints. It must end well.
fn printed(command: &mut Command) -> String {
    let out = command.output().expect("a run");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{command:?}: {errors}");
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Edits `file` again and again, and gives the median time from an edit
/// to the end of `run`, in milliseconds, and what each version printed.
fn edits(file: &Path, versions: &[String; 2], run: &dyn Fn() -> String) -> (f64, [String; 2]) {
    let mut last = [String::new(), String::new()];
    let mut times = Vec::new();
    // The first run warms the caches, and is not counted.
    for turn in 0..=RUNS {
        let version = turn % 2;
        fs::write(file, &versions[version]).expect("an edit");
        let start = Instant::now();
        last[version] = run();
        if turn > 0 {
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    (median(times), last)
}

/// Fails unless `ruchy run` is faster than `cargo build --release` and a
/// run of the reference on every program. Cargo is timed with and without
/// incremental builds, and the faster of the two counts.
#[test]
#[ignore = "a measurement"]
fn an_edit_shows_its_result_sooner_than_with_cargo() {
    let tmp = fresh("r3");
    fs::create_dir_all(tmp.join("src")).expect("a directory");
    let manifest = "[package]\nname = \"bench\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
    fs::write(tmp.join("Cargo.toml"), manifest).expect("a file");
    let (source, program) = (tmp.join("src/main.rs"), tmp.join("program.ruchy"));
    let host = host();
    println!("program\truchy ms\tcargo ms\tincremental ms\treference ms\ttimes");
    let mut lost = Vec::new();
    for (name, ruchy, rust) in EDITS {
        let versions = edited(&text(name, "ruchy"), "def main", ruchy);
        let (ours, shown) = edits(&program, &versions, &|| {
            printed(
                Command::new(env!("CARGO_BIN_EXE_ruchy"))
                    .arg("run")
                    .arg(&program),
            )
        });
        let versions = edited(&text(name, "rs"), "fn main", rust);
        let mut cargo = Vec::new();
        for incremental in ["0", "1"] {
            let target = tmp.join(format!("target-{incremental}"));
            let (took, reference) = edits(&source, &versions, &|| {
                printed(
                    Command::new("cargo")
                        .args(["build", "--release", "--quiet", "--offline"])
                        .current_dir(&tmp)
                        .env("CARGO_INCREMENTAL", incremental)
                        .env("CARGO_TARGET_DIR", &target),
                );
                printed(&mut Command::new(target.join("release/bench")))
            });
            assert_eq!(reference, shown, "{name}");
            cargo.push(took);
        }
        // The programs are for the edit loop, not for long runs.
        let built = tmp.join("target-1/release/bench");
        let runs = (0..RUNS).map(|_| {
            let start = Instant::now();
            printed(&mut Command::new(&built));
            start.elapsed().as_secs_f64() * 1e3
        });
        let alone = median(runs.collect());
        assert!(alone < 100.0, "{name}: the reference runs {alone:.0} ms");
        let best = cargo[0].min(cargo[1]);
        println!(
            "{name}\t{ours:.1}\t{:.1}\t{:.1}\t{alone:.1}\t{:.1}",
            cargo[0],
            cargo[1],
            best / ours
        );
        if ours >= best {
            lost.push(name);
        }
    }
    fs::remove_dir_all(&tmp).expect("removed");
    host.counts_with_all_cores();
    assert!(lost.is_empty(), "cargo was as fast: {lost:?}");
}
