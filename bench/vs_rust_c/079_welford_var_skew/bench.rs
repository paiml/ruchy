fn main() {
    const COUNT: usize = 256;
    let mut mean = 0.0f64;
    let mut m2 = 0.0f64;
    let mut m3 = 0.0f64;
    for idx in 0..COUNT {
        let n1 = (idx + 1) as f64;
        let raw = ((idx * 37 + 13) % 97) as f64 * 0.125;
        let sample = raw + (raw * raw) * 0.04 - 2.2;
        let delta = sample - mean;
        let delta_n = delta / n1;
        let term1 = delta * delta_n * idx as f64;
        mean += delta_n;
        m3 += term1 * delta_n * (n1 - 2.0) - 3.0 * delta_n * m2;
        m2 += term1;
    }
    let n_f = COUNT as f64;
    let variance = m2 / n_f;
    let std_dev = variance.sqrt();
    let denom = variance * std_dev;
    let skewness = if denom > 1e-12 {
        (m3 / n_f) / denom
    } else {
        0.0
    };
    println!("{:.1}", ((mean + variance + skewness) * 10000.0).round_ties_even());
}
