fn swish_beta(x: f64, beta: f64) -> f64 { x * (1.0 + (-beta * x).exp()).recip() }
fn main() { println!("{:.6}", swish_beta(1.25, 1.5) + swish_beta(-0.75, 2.0) + swish_beta(0.5, 0.8)); }
