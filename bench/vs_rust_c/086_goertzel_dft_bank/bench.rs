fn main() {
    const N_SAMPLES: usize = 256;
    const N_BINS: usize = 12;
    let mut sig = [0.0f64; N_SAMPLES];
    for (t, slot) in sig.iter_mut().enumerate() {
        let u = ((t * 17 + 5) % 31) as f64 * 0.08 - 1.2;
        let v = ((t * 29 + 11) % 23) as f64 * 0.05 - 0.55;
        *slot = u + v * u * 0.25;
    }
    let mut power_sum = 0.0f64;
    for bin in 0..N_BINS {
        let coeff = 1.92 - bin as f64 * 0.145;
        let mut s1 = 0.0f64;
        let mut s2 = 0.0f64;
        for &x in &sig {
            let s0 = x + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let bin_power = s1 * s1 + s2 * s2 - coeff * s1 * s2;
        power_sum += bin_power / N_SAMPLES as f64;
    }
    println!("{:.1}", (power_sum * 100.0).round_ties_even());
}
