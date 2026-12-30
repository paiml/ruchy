fn dense_gemv(mat: &[f64], vec: &[f64], cols: usize) -> f64 {
    mat.chunks_exact(cols)
        .map(|row| row.iter().zip(vec.iter()).map(|(a, b)| a * b).sum::<f64>())
        .sum()
}

fn main() {
    let (rows, cols) = (64usize, 48usize);
    let mut mat = vec![0.0f64; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            mat[r * cols + c] = ((r * 3 + c * 5) % 17) as f64 * 0.25;
        }
    }
    let vec: Vec<f64> = (0..cols).map(|c| ((c * 2 + 1) % 9) as f64 * 0.5).collect();
    let res = (dense_gemv(&mat, &vec, cols) * 8.0).round();
    println!("{res:.1}");
}
