fn main() {
    let mut sv_acc = 0.0f64;
    for sample in 0..96usize {
        let s_f = sample as f64;
        let m00 = 1.5 + 0.17 * ((sample * 7 + 2) % 13) as f64 - 0.01 * s_f;
        let m01 = -0.8 + 0.19 * ((sample * 11 + 5) % 11) as f64;
        let m10 = 0.4 + 0.13 * ((sample * 13 + 3) % 17) as f64;
        let m11 = 1.2 + 0.11 * ((sample * 5 + 7) % 19) as f64 + 0.008 * s_f;
        let e_val = 0.5 * (m00 + m11);
        let f_val = 0.5 * (m00 - m11);
        let g_val = 0.5 * (m01 + m10);
        let h_val = 0.5 * (m01 - m10);
        let q_mag = (e_val * e_val + h_val * h_val).sqrt();
        let r_mag = (f_val * f_val + g_val * g_val).sqrt();
        let sigma_hi = q_mag + r_mag;
        let sigma_lo = (q_mag - r_mag).abs();
        let cond = if sigma_lo > 1e-12 {
            sigma_hi / sigma_lo
        } else {
            sigma_hi
        };
        sv_acc += sigma_hi * 2.0 + sigma_lo + cond * 0.1;
    }
    println!("{:.1}", (sv_acc * 1000.0).round_ties_even());
}
