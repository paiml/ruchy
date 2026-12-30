fn layernorm_slice(feat: &[f64], scale: &[f64], shift: &[f64], base: usize, width: usize) -> f64 {
    let mut mu = 0.0f64;
    for c in 0..width {
        mu += feat[base + c];
    }
    mu /= width as f64;
    let mut var_acc = 0.0f64;
    for c in 0..width {
        let centered = feat[base + c] - mu;
        var_acc += centered * centered;
    }
    let inv_std = 1.0 / (var_acc / width as f64 + 1.0e-5).sqrt();
    let mut energy = 0.0f64;
    for c in 0..width {
        let y = (feat[base + c] - mu) * inv_std * scale[c] + shift[c];
        energy += y * y;
    }
    energy
}

fn main() {
    let batch = 16usize;
    let width = 64usize;
    let mut feat = vec![0.0f64; batch * width];
    let scale: Vec<f64> = (0..width).map(|c| 0.8 + (c % 9) as f64 * 0.05).collect();
    let shift: Vec<f64> = (0..width).map(|c| (c % 5) as f64 * 0.1 - 0.2).collect();
    for b in 0..batch {
        for c in 0..width {
            feat[b * width + c] = ((b * 43 + c * 19 + 3) % 71) as f64 * 0.08 - 2.0;
        }
    }
    let mut acc = 0.0f64;
    for b in 0..batch {
        acc += layernorm_slice(&feat, &scale, &shift, b * width, width);
    }
    println!("{:.1}", (acc * 1000.0).round_ties_even());
}
