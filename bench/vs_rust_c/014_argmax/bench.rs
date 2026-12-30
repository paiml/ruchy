fn main() {
    let scores: Vec<u64> = (0..2048u64)
        .map(|i| (i * 199 + 47) % 1009 + (i % 7) * 13)
        .collect();
    let mut best_idx = 0usize;
    let mut best_val = scores[0];
    for (i, &val) in scores.iter().enumerate().skip(1) {
        if val > best_val {
            best_val = val;
            best_idx = i;
        }
    }
    println!("{}", best_idx as u64 * 10000 + best_val);
}
