//! How fast the engines run the programs of `corpus/`. Not a check of
//! a result: run it with
//! `cargo test --release --test speed -- --ignored --nocapture`.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::vm::{run_with, Engine};
use std::path::PathBuf;
use std::time::Instant;

/// How many times each engine runs a program: the best time counts.
const RUNS: usize = 5;

fn timed(src: &str, engine: Engine) -> (String, f64) {
    let module = lower(&check(&parse(src).expect("parse")).expect("check"));
    let mut best = f64::MAX;
    let mut value = String::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        value = run_with(&module, &mut Vec::new(), engine).expect("run");
        best = best.min(start.elapsed().as_secs_f64());
    }
    (value, best)
}

#[test]
#[ignore = "a measurement"]
fn the_engines_timed() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the corpus")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "ruchy"))
        .collect();
    paths.sort();
    let mut logs = 0.0;
    for path in &paths {
        let src = std::fs::read_to_string(path).expect("a program");
        let (slow_value, slow) = timed(&src, Engine::Interpreter);
        let (fast_value, fast) = timed(&src, Engine::Jit);
        assert_eq!(slow_value, fast_value);
        logs += (slow / fast).ln();
        println!(
            "{}: interpreter {:.1} ms, jit {:.1} ms, {:.2}x",
            path.file_stem().and_then(|s| s.to_str()).unwrap_or("?"),
            slow * 1e3,
            fast * 1e3,
            slow / fast
        );
    }
    println!(
        "geometric mean of {}: {:.2}x",
        paths.len(),
        (logs / paths.len() as f64).exp()
    );
}
