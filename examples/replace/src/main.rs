//! Times each function against the loop it was: `cargo run --release`.

use std::hint::black_box;
use std::time::{Duration, Instant};

type Level = fn(&[f32]) -> f32;

/// The time of one call: the least of many rounds, each long enough for the
/// clock.
fn time(f: Level, x: &[f32], calls: u32) -> Duration {
    let round = || {
        let start = Instant::now();
        for _ in 0..calls {
            black_box(f(black_box(x)));
        }
        start.elapsed() / calls
    };
    (0..50).map(|_| round()).min().unwrap_or_default()
}

fn main() {
    let pairs: [(&str, Level, Level); 2] = [
        ("peak", meter::before::peak, meter::peak),
        ("energy", meter::before::energy, meter::energy),
    ];
    println!("function  samples  before ns  now ns  times faster");
    for (name, before, now) in pairs {
        for len in [64, 1024, 16_384] {
            let x: Vec<f32> = (0..len).map(|i| (i as f32 * 0.1).sin()).collect();
            let calls = 1_000_000 / len as u32;
            let [was, is] = [before, now].map(|f| time(f, &x, calls).as_nanos().max(1));
            let gain = was as f64 / is as f64;
            println!("{name:8} {len:8} {was:10} {is:7} {gain:13.1}");
        }
    }
}
