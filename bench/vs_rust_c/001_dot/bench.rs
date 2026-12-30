fn dot_kernel(lhs: &[f64], rhs: &[f64]) -> f64 {
    lhs.iter().zip(rhs.iter()).map(|(a, b)| a * b).sum()
}

fn main() {
    let count = 2048usize;
    let lhs: Vec<f64> = (0..count).map(|i| ((i * 3 + 1) % 11) as f64 * 0.5).collect();
    let rhs: Vec<f64> = (0..count).map(|i| ((i * 5 + 2) % 13) as f64 * 0.25).collect();
    let res = (dot_kernel(&lhs, &rhs) * 16.0).round();
    println!("{res:.1}");
}
