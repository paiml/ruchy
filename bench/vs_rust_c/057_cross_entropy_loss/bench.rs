fn sample_nll(logits: &[f64], offset: usize, classes: usize, target: usize) -> f64 {
    let mut hi = logits[offset];
    for c in 1..classes {
        hi = hi.max(logits[offset + c]);
    }
    let mut sum_exp = 0.0f64;
    for c in 0..classes {
        sum_exp += (logits[offset + c] - hi).exp();
    }
    let lse = hi + sum_exp.ln();
    lse - logits[offset + target]
}

fn main() {
    let batch = 32usize;
    let classes = 32usize;
    let mut logits = vec![0.0f64; batch * classes];
    let mut total_loss = 0.0f64;
    for b in 0..batch {
        for c in 0..classes {
            logits[b * classes + c] = ((b * 37 + c * 17 + 5) % 47) as f64 * 0.15 - 3.5;
        }
        let target = (b * 7 + 3) % classes;
        total_loss += sample_nll(&logits, b * classes, classes, target);
    }
    println!("{:.1}", ((total_loss / batch as f64) * 10000.0).round_ties_even());
}
