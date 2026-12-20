fn gelu_approx(z: f64) -> f64 {
    let c = (2.0_f64 / std::f64::consts::PI).sqrt();
    0.5 * z * (1.0 + (c * (z + 0.044715 * z.powi(3))).tanh())
}
fn adapter(x: [f64; 2], a: [f64; 2], b: f64, s: f64) -> f64 {
    let dot: f64 = x.iter().zip(a).map(|(u, v)| u * v).sum();
    gelu_approx(x[0] + dot * b * s)
}
fn main() {
    println!("{:?}", adapter([0.8, -0.4], [0.5, 0.25], 0.75, 0.5) + adapter([0.3, 0.9], [0.2, 0.6], 0.4, 0.25));
}
