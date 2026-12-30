fn rmsnorm_row(hidden: &[f64], gamma: &[f64], row_off: usize, dim: usize) -> f64 {
    let mut sq_sum = 0.0f64;
    for d in 0..dim {
        let v = hidden[row_off + d];
        sq_sum += v * v;
    }
    let inv_rms = 1.0 / (sq_sum / dim as f64 + 1.0e-6).sqrt();
    let mut row_out = 0.0f64;
    for d in 0..dim {
        let normed = hidden[row_off + d] * inv_rms * gamma[d];
        row_out += normed * (d % 7 + 1) as f64;
    }
    row_out
}

fn main() {
    let seq_len = 16usize;
    let hidden_dim = 64usize;
    let mut hidden = vec![0.0f64; seq_len * hidden_dim];
    let gamma: Vec<f64> = (0..hidden_dim)
        .map(|d| 0.75 + ((d * 5 + 1) % 11) as f64 * 0.05)
        .collect();
    for t in 0..seq_len {
        for d in 0..hidden_dim {
            hidden[t * hidden_dim + d] = ((t * 31 + d * 13 + 7) % 53) as f64 * 0.1 - 2.5;
        }
    }
    let mut total = 0.0f64;
    for t in 0..seq_len {
        total += rmsnorm_row(&hidden, &gamma, t * hidden_dim, hidden_dim);
    }
    println!("{:.1}", (total * 1000.0).round_ties_even());
}
