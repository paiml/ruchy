fn main() {
    let n_samples = 512usize;
    let n_taps = 15usize;
    let wav: Vec<f64> = (0..n_samples)
        .map(|i| {
            let t = i as f64;
            (t * 0.09).sin() + 0.5 * (t * 0.73).cos()
        })
        .collect();
    let taps: Vec<f64> = (0..n_taps)
        .map(|k| {
            let d = k as f64 - 7.0;
            (-0.12 * d * d).exp() * 0.2
        })
        .collect();
    let mut rms_acc = 0.0f64;
    for i in n_taps..n_samples {
        let mut y = 0.0f64;
        for k in 0..n_taps {
            y += taps[k] * wav[i - k];
        }
        rms_acc += y * y;
    }
    let rms = (rms_acc / (n_samples - n_taps) as f64).sqrt();
    println!("{:.1}", (rms * 10000.0).round_ties_even());
}
