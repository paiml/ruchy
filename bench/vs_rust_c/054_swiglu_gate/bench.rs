fn swiglu_elem(gate_v: f64, up_v: f64) -> f64 {
    let swish = gate_v / (1.0 + (-gate_v).exp());
    swish * up_v
}

fn main() {
    let ffn_dim = 1024usize;
    let gate_buf: Vec<f64> = (0..ffn_dim)
        .map(|k| ((k * 19 + 3) % 67) as f64 * 0.12 - 4.0)
        .collect();
    let up_buf: Vec<f64> = (0..ffn_dim)
        .map(|k| ((k * 23 + 11) % 59) as f64 * 0.1 - 2.9)
        .collect();
    let mut ffn_out = 0.0f64;
    for k in 0..ffn_dim {
        let act = swiglu_elem(gate_buf[k], up_buf[k]);
        let proj_w = ((k * 7 + 1) % 13) as f64 * 0.05 - 0.3;
        ffn_out += act * proj_w;
    }
    println!("{:.1}", (ffn_out * 1000.0).round_ties_even());
}
