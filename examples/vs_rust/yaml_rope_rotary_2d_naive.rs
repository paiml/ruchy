fn rope2d(x0: f64, x1: f64, theta: f64) -> f64 {
    let (s, c) = theta.sin_cos();
    (x0 * c - x1 * s) + (x0 * s + x1 * c)
}
fn main() { println!("{:?}", rope2d(0.75, -0.25, 0.5) + rope2d(0.4, 0.8, 1.25)); }
