fn main() {
    let positions = 16usize;
    let half_dim = 32usize;
    let inv_freq: Vec<f64> = (0..half_dim)
        .map(|p| 10000.0f64.powf((-2.0 * p as f64) / (half_dim * 2) as f64))
        .collect();
    let mut rotated_sum = 0.0f64;
    for pos in 0..positions {
        let pos_f = pos as f64;
        for p in 0..half_dim {
            let angle = pos_f * inv_freq[p];
            let cs = angle.cos();
            let sn = angle.sin();
            let q_even = ((pos * 17 + p * 7 + 1) % 31) as f64 * 0.1 - 1.5;
            let q_odd = ((pos * 13 + p * 11 + 5) % 29) as f64 * 0.1 - 1.4;
            let r_even = q_even * cs - q_odd * sn;
            let r_odd = q_even * sn + q_odd * cs;
            rotated_sum += r_even * 0.75 + r_odd * 1.25;
        }
    }
    println!("{:.1}", (rotated_sum * 1000.0).round_ties_even());
}
