fn main() {
    let row_ptr = [0usize, 2, 4, 6, 8];
    let col_idx = [0usize, 2, 1, 3, 0, 3, 1, 2];
    let vals = [1.5f32, 2.0, -1.0, 3.0, 0.5, 4.0, 2.5, -0.5];
    let dense_b = [
        1.0f32, 2.0, 3.0,
        4.0, 5.0, 6.0,
        7.0, 8.0, 9.0,
        10.0, 11.0, 12.0,
    ];
    let ncols = 3usize;
    let mut out = [0.0f32; 12];
    for r in 0..4 {
        for p in row_ptr[r]..row_ptr[r + 1] {
            let c = col_idx[p];
            let v = vals[p];
            for j in 0..ncols {
                out[r * ncols + j] += v * dense_b[c * ncols + j];
            }
        }
    }
    let total: f32 = out.iter().sum();
    println!("{:.1}", (total as f64 * 100.0).round());
}
