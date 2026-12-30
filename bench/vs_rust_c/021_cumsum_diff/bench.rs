fn main() {
    let wave: Vec<f64> = (0..512)
        .map(|t| (t as f64 * 0.125).sin() + (t as f64 * 0.0625).cos())
        .collect();
    let variation: f64 = wave.windows(2).map(|w| (w[1] - w[0]).abs()).sum();
    println!("{:.1}", (variation * 1000.0).round());
}
