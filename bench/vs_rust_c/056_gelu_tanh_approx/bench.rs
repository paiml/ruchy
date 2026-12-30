fn gelu_tanh_approx(z: f64) -> f64 {
    let c_sqrt_2_pi = 0.7978845608028654;
    let cubic = z + 0.044715 * z * z * z;
    0.5 * z * (1.0 + (c_sqrt_2_pi * cubic).tanh())
}

fn main() {
    let count = 1024usize;
    let mut approx_sum = 0.0f64;
    let mut sq_sum = 0.0f64;
    for idx in 0..count {
        let x = idx as f64 * 0.01 - 5.12;
        let approx = gelu_tanh_approx(x);
        approx_sum += approx;
        sq_sum += approx * approx;
    }
    println!("{:.1}", ((approx_sum + sq_sum * 0.25) * 100.0).round_ties_even());
}
