fn rms(x: [f64; 2], g: [f64; 2]) -> f64 {
    let inv = (0.5 * (x[0] * x[0] + x[1] * x[1]) + 1e-5).sqrt().recip();
    x[0] * inv * g[0] + x[1] * inv * g[1]
}
fn main() { println!("{:.6}", rms([1.5, -0.5], [0.8, 1.2]) + rms([0.4, 2.1], [1.1, 0.9])); }
