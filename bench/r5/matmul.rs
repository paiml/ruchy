fn main() {
    let a: Vec<f64> = (0..4096).map(|i| (i % 7) as f64 * 0.25).collect();
    let mut c = vec![0.0f64; 4096];
    for (row, sums) in a.chunks_exact(64).zip(c.chunks_exact_mut(64)) {
        for (&x, other) in row.iter().zip(a.chunks_exact(64)) {
            for (sum, &y) in sums.iter_mut().zip(other) {
                *sum += x * y;
            }
        }
    }
    let mut acc = 0.0f64;
    for v in &c {
        acc += v;
    }
    println!("{acc:?}");
}
