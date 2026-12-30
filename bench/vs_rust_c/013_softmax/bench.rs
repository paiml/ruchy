fn main() {
    let vocab = 64usize;
    let logits: Vec<f64> = (0..vocab)
        .map(|j| ((j * 5 + 2) % 19) as f64 * 0.25 - 2.0)
        .collect();
    let peak = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let weights: Vec<f64> = logits.iter().map(|&z| (z - peak).exp()).collect();
    let denom: f64 = weights.iter().sum();
    let expected: f64 = weights
        .iter()
        .enumerate()
        .map(|(j, &w)| (w / denom) * (j + 1) as f64)
        .sum();
    println!("{:.1}", (expected * 1000.0).round());
}
