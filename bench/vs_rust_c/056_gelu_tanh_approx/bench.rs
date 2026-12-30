fn gelu_tanh_approx(z: f64) -> f64 {
    let c_sqrt_2_pi = 0.7978845608028654;
    let cubic = z + 0.044715 * z * z * z;
    0.5 * z * (1.0 + (c_sqrt_2_pi * cubic).tanh())
}

fn erf_approx(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-ax * ax).exp();
    sign * y
}

fn main() {
    let count = 1024usize;
    let mut approx_sum = 0.0f64;
    let mut max_gap = 0.0f64;
    for idx in 0..count {
        let x = idx as f64 * 0.01 - 5.12;
        let approx = gelu_tanh_approx(x);
        let exact = 0.5 * x * (1.0 + erf_approx(x / std::f64::consts::SQRT_2));
        approx_sum += approx;
        max_gap = max_gap.max((approx - exact).abs());
    }
    println!("{:.1}", ((approx_sum + max_gap * 1000.0) * 100.0).round_ties_even());
}
