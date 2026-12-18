//! How fast the engines run. Not a check of a result: run it with
//! `cargo test --release --test speed -- --ignored --nocapture`.

use ruchy::check::check;
use ruchy::lower::lower;
use ruchy::parse::parse;
use ruchy::vm::{run_with, Engine};
use std::time::Instant;

const LOOP: &str = "def main : Int :=\n  let mut acc := 0\n  \
    for i in 0..50000000 do\n    acc := acc + i * 3 - i / 7 + i % 5\n  acc\n";

const FLOAT: &str = "def main : f64 :=\n  let mut x := 0.0\n  let mut i := 0\n  \
    while i < 50000000 do\n    x := x * 0.999 + 1.5\n    i := i + 1\n  x\n";

const CALLS: &str = "def fib (n : Int) : Int := if n < 2 then n else fib (n - 1) + fib (n - 2)\n\
    def main : Int := fib 32\n";

fn timed(src: &str, engine: Engine) -> (String, f64) {
    let module = lower(&check(&parse(src).expect("parse")).expect("check"));
    let start = Instant::now();
    let value = run_with(&module, &mut Vec::new(), engine).expect("run");
    (value, start.elapsed().as_secs_f64())
}

#[test]
#[ignore = "a measurement"]
fn the_engines_timed() {
    for (name, src) in [("loop", LOOP), ("float", FLOAT), ("calls", CALLS)] {
        let (slow_value, slow) = timed(src, Engine::Interpreter);
        let (fast_value, fast) = timed(src, Engine::Jit);
        assert_eq!(slow_value, fast_value);
        println!(
            "{name}: interpreter {slow:.3} s, jit {fast:.3} s, {:.2}x",
            slow / fast
        );
    }
}
