fn main() {
    let (feats, rows) = (32usize, 64usize);
    let mut w = vec![0.0f64; feats];
    let mut xmat = vec![0.0f64; rows * feats];
    let mut targets = vec![0.0f64; rows];
    for r in 0..rows {
        targets[r] = ((r * 5 + 1) % 11) as f64 * 0.25;
        for f in 0..feats {
            xmat[r * feats + f] = ((r + f * 3) % 9) as f64 * 0.125;
        }
    }
    let lr = 0.01f64;
    let lambda = 0.05f64;
    for _ in 0..4 {
        let mut grad = vec![0.0f64; feats];
        for r in 0..rows {
            let mut pred = 0.0f64;
            for f in 0..feats {
                pred += xmat[r * feats + f] * w[f];
            }
            let err = pred - targets[r];
            for f in 0..feats {
                grad[f] += err * xmat[r * feats + f];
            }
        }
        for f in 0..feats {
            w[f] -= lr * (grad[f] / rows as f64 + lambda * w[f]);
        }
    }
    let total: f64 = w.iter().sum();
    println!("{:.1}", (total * 10000.0).round());
}
