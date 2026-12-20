fn main() {
    let wave = vec![2.0f64, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0];
    let dc: f64 = wave.iter().sum();
    let mut re1 = 0.0;
    for (n, &x) in wave.iter().enumerate() {
        let ang = -2.0 * std::f64::consts::PI * (n as f64) / 8.0;
        re1 += x * ang.cos();
    }
    println!("{:.6}", dc + re1);
}
