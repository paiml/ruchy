fn main() {
    let width = 256usize;
    let mut curr: Vec<f64> = (0..width).map(|p| ((p * 11) % 23) as f64 * 0.5).collect();
    let mut next = vec![0.0f64; width];
    for _ in 0..16 {
        next[0] = curr[0];
        next[width - 1] = curr[width - 1];
        for pos in 1..(width - 1) {
            next[pos] = 0.25 * curr[pos - 1] + 0.5 * curr[pos] + 0.25 * curr[pos + 1];
        }
        curr.copy_from_slice(&next);
    }
    let total: f64 = curr.iter().sum();
    println!("{:.1}", (total * 100.0).round());
}
