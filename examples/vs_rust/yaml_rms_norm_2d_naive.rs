fn rms(x0: f64, x1: f64, g0: f64, g1: f64) -> f64 {
    let inv = 1.0 / (0.5 * (x0 * x0 + x1 * x1) + 1e-5).sqrt();
    (x0 * inv) * g0 + (x1 * inv) * g1
}
fn main() { println!("{:.6}", rms(1.5, -0.5, 0.8, 1.2) + rms(0.4, 2.1, 1.1, 0.9)); }
