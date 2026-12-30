fn channel_snr_metric(samples: &[f64], start_idx: usize, width: usize) -> f64 {
    let mut max_mag = 0.0f64;
    for k in 0..width {
        max_mag = max_mag.max(samples[start_idx + k].abs());
    }
    let step = max_mag / 63.0;
    let mut sig_pow = 0.0f64;
    let mut noise_pow = 0.0f64;
    for k in 0..width {
        let v = samples[start_idx + k];
        let q = (v / step).round_ties_even().clamp(-63.0, 63.0);
        let err = v - q * step;
        sig_pow += v * v;
        noise_pow += err * err;
    }
    sig_pow / (noise_pow + 1.0e-6)
}

fn main() {
    let channels = 16usize;
    let width = 64usize;
    let mut tensor = vec![0.0f64; channels * width];
    for ch in 0..channels {
        let gain = (ch % 5 + 1) as f64 * 0.375;
        for k in 0..width {
            let raw = ((ch * 23 + k * 11 + 7) % 83) as f64 - 41.0;
            tensor[ch * width + k] = raw * gain * 0.0625;
        }
    }
    let mut snr_sum = 0.0f64;
    for ch in 0..channels {
        snr_sum += channel_snr_metric(&tensor, ch * width, width);
    }
    println!("{:.1}", (snr_sum * 10.0).round_ties_even());
}
