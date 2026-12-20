#[inline(always)]
fn cdf(z: f64) -> f64 { 0.5 * (1.0 + (z * 0.7978845608028654).tanh()) }
fn main() { println!("{:?}", cdf(1.0) + cdf(-0.5) + cdf(1.96)); }
