fn main() {
    let n = 256usize;
    let k_top = 8usize;
    let mut scores = vec![0.0f64; n];
    let mut picked = vec![false; n];
    for i in 0..n {
        let term = ((i * 53 + 17) % 251) as f64 * 0.125;
        let wave = (i as f64 * 0.15).sin() * 4.0;
        scores[i] = term + wave;
    }
    let mut weighted = 0.0f64;
    for rank in 0..k_top {
        let mut best_pos = 0usize;
        let mut best_val = -1_000_000.0f64;
        for i in 0..n {
            if !picked[i] && scores[i] > best_val {
                best_val = scores[i];
                best_pos = i;
            }
        }
        picked[best_pos] = true;
        weighted += best_val * (k_top - rank) as f64 + best_pos as f64 * 0.01;
    }
    println!("{:.1}", (weighted * 1000.0).round_ties_even());
}
