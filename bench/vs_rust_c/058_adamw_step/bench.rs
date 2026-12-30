fn main() {
    let n_params = 128usize;
    let steps = 10usize;
    let lr = 0.01f64;
    let beta1 = 0.9f64;
    let beta2 = 0.999f64;
    let wd = 0.01f64;
    let eps = 1.0e-8f64;
    let mut theta: Vec<f64> = (0..n_params)
        .map(|p| ((p * 11 + 3) % 41) as f64 * 0.05 - 1.0)
        .collect();
    let mut mom1 = vec![0.0f64; n_params];
    let mut mom2 = vec![0.0f64; n_params];
    let mut b1_pow = 1.0f64;
    let mut b2_pow = 1.0f64;
    for step in 1..=steps {
        b1_pow *= beta1;
        b2_pow *= beta2;
        let corr1 = 1.0 - b1_pow;
        let corr2 = 1.0 - b2_pow;
        for p in 0..n_params {
            let grad = 0.25 * theta[p] + ((step * 7 + p) as f64 * 0.1).sin() * 0.1;
            let m_next = beta1 * mom1[p] + (1.0 - beta1) * grad;
            let v_next = beta2 * mom2[p] + (1.0 - beta2) * grad * grad;
            mom1[p] = m_next;
            mom2[p] = v_next;
            let m_hat = m_next / corr1;
            let v_hat = v_next / corr2;
            let decayed = theta[p] * (1.0 - lr * wd);
            theta[p] = decayed - lr * m_hat / (v_hat.sqrt() + eps);
        }
    }
    let norm_sq: f64 = theta.iter().map(|&x| x * x).sum();
    println!("{:.1}", (norm_sq * 10000.0).round_ties_even());
}
