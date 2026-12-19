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

/// Reads and writes of a vector by index.
const VECTOR: &str = "def main : f64 :=\n  let mut xs := zeros 1000\n  let mut acc := 0.0\n  \
    for round in 0..5000 do\n    for i in 0..1000 do\n      xs[i] := xs[i] * 0.5 + 1.0\n      \
    acc := acc + xs[i]\n  acc\n";

/// A built-in over a vector, with a function value.
const FOLD: &str = "def main : f64 :=\n  let xs := zeros 1000\n  let mut acc := 0.0\n  \
    for round in 0..3000 do\n    acc := fold (fun a x => a + x + 1.0) acc xs\n  acc\n";

/// Variants and `match`: a list built and walked.
const LIST: &str = "type L := | Nil | Cons Int L\n\
    def build (n : Int) (l : L) : L := if n == 0 then l else build (n - 1) (Cons n l)\n\
    def total_of (l : L) (acc : Int) : Int := match l | Nil => acc | Cons x rest => total_of rest (acc + x)\n\
    def main : Int :=\n  let mut acc := 0\n  for round in 0..300 do\n    \
    acc := acc + total_of (build 10000 Nil) 0\n  acc\n";

/// Records and tuples in a loop.
const RECORD: &str = "type Pt := {x : Int, y : Int}\n\
    def step (p : Pt) : Pt := {x := p.y + 1, y := p.x}\n\
    def main : Int :=\n  let mut p := {x := 0, y := 0}\n  for i in 0..3000000 do\n    p := step p\n  p.x + p.y\n";

fn timed(src: &str, engine: Engine) -> (String, f64) {
    let module = lower(&check(&parse(src).expect("parse")).expect("check"));
    let start = Instant::now();
    let value = run_with(&module, &mut Vec::new(), engine).expect("run");
    (value, start.elapsed().as_secs_f64())
}

#[test]
#[ignore = "a measurement"]
fn the_engines_timed() {
    for (name, src) in [
        ("loop", LOOP),
        ("float", FLOAT),
        ("calls", CALLS),
        ("vector", VECTOR),
        ("fold", FOLD),
        ("list", LIST),
        ("record", RECORD),
    ] {
        let (slow_value, slow) = timed(src, Engine::Interpreter);
        let (fast_value, fast) = timed(src, Engine::Jit);
        assert_eq!(slow_value, fast_value);
        println!(
            "{name}: interpreter {slow:.3} s, jit {fast:.3} s, {:.2}x",
            slow / fast
        );
    }
}
