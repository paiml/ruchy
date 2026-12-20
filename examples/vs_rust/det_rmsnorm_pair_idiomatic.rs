fn rmsnorm_dot(xs: [f64; 2], eps: f64) -> f64 {
    let ms = xs.iter().map(|v| v * v).sum::<f64>() * 0.5 + eps;
    xs.iter().map(|v| v / ms.sqrt()).sum()
}
fn main() {
    println!("{:?}", rmsnorm_dot([3.0, 4.0], 1e-5) + rmsnorm_dot([1.25, -2.5], 1e-5));
}
