#[inline(always)]
fn rms(a: f64, b: f64, e: f64) -> f64 { (a + b) / (0.5 * (a * a + b * b) + e).sqrt() }
fn main() { println!("{:?}", rms(3.0, 4.0, 1e-5) + rms(1.25, -2.5, 1e-5)); }
