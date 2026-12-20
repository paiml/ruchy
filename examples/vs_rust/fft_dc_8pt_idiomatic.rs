fn main() {
    let wave = [2.0f64, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0];
    let dc: f64 = wave.iter().copied().sum();
    let re1: f64 = wave.iter().enumerate().map(|(n, &x)| x * (-std::f64::consts::FRAC_PI_4 * n as f64).cos()).sum();
    println!("{:.6}", dc + re1);
}
