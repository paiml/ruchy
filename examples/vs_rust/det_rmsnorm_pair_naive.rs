fn rmsnorm_dot(a: f64, b: f64, eps: f64) -> f64 {
    let inv = 1.0 / ((a * a + b * b) * 0.5 + eps).sqrt();
    a * inv + b * inv
}
fn main() {
    println!("{:?}", rmsnorm_dot(3.0, 4.0, 1e-5) + rmsnorm_dot(1.25, -2.5, 1e-5));
}
