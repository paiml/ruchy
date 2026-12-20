fn main() {
    let x = vec![0.0f64, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0];
    let mut im2 = 0.0;
    for (n, &v) in x.iter().enumerate() {
        im2 += -v * (2.0 * std::f64::consts::PI * (2 * n) as f64 / 8.0).sin();
    }
    let dc: f64 = x.iter().sum();
    println!("{:.6}", im2.abs() + dc.abs());
}
