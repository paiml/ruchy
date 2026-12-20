fn cholesky_3x3(a: &[f64]) -> Vec<f64> {
    let n = 3;
    let mut l = vec![0.0f64; n * n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = 0.0;
            for k in 0..j {
                s += l[i * n + k] * l[j * n + k];
            }
            if i == j {
                l[i * n + j] = (a[i * n + i] - s).sqrt();
            } else {
                l[i * n + j] = (a[i * n + j] - s) / l[j * n + j];
            }
        }
    }
    l
}
fn main() {
    let mat = vec![4.0, 2.0, 0.0, 2.0, 5.0, 1.0, 0.0, 1.0, 6.0];
    let l = cholesky_3x3(&mat);
    println!("{:.6}", l[0] + l[4] + l[8] + l[3]);
}
