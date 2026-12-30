fn main() {
    let dim = 32usize;
    let cells = dim * dim;
    let left_m: Vec<f64> = (0..cells).map(|i| ((i % 7) + 1) as f64 * 0.25).collect();
    let right_m: Vec<f64> = (0..cells).map(|i| (((i * 3) % 5) + 1) as f64 * 0.25).collect();
    let mut prod_m = vec![0.0f64; cells];
    for r in 0..dim {
        for k in 0..dim {
            let pivot = left_m[r * dim + k];
            for c in 0..dim {
                prod_m[r * dim + c] += pivot * right_m[k * dim + c];
            }
        }
    }
    let total: f64 = prod_m.iter().sum();
    println!("{:.1}", (total * 16.0).round());
}
