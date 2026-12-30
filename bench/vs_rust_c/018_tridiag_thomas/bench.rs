fn main() {
    let n = 64usize;
    let sub = vec![-1.0f64; n];
    let mut diag = vec![4.0f64; n];
    let sup = vec![-1.0f64; n];
    let mut rhs: Vec<f64> = (0..n).map(|i| ((i % 7) + 1) as f64).collect();
    for i in 1..n {
        let factor = sub[i] / diag[i - 1];
        diag[i] -= factor * sup[i - 1];
        rhs[i] -= factor * rhs[i - 1];
    }
    let mut sol = vec![0.0f64; n];
    sol[n - 1] = rhs[n - 1] / diag[n - 1];
    for idx in (0..(n - 1)).rev() {
        sol[idx] = (rhs[idx] - sup[idx] * sol[idx + 1]) / diag[idx];
    }
    let total: f64 = sol.iter().sum();
    println!("{:.1}", (total * 1000.0).round());
}
