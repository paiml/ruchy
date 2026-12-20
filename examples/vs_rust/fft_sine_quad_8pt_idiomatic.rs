fn main() {
    let x = [0.0f64, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0];
    let im2: f64 = x.iter().enumerate().map(|(n, &v)| -v * (std::f64::consts::FRAC_PI_2 * n as f64).sin()).sum();
    let dc: f64 = x.iter().copied().sum();
    println!("{:.6}", im2.abs() + dc.abs());
}
