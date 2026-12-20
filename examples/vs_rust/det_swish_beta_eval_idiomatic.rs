fn swish_beta(x: f64, beta: f64) -> f64 { x / (1.0 + (-beta * x).exp()) }
fn main() {
    let pts = [(1.25f64, 1.5), (-0.75, 2.0), (0.5, 0.8)];
    let sum: f64 = pts.iter().map(|&(x, b)| swish_beta(x, b)).sum();
    println!("{sum:.6}");
}
