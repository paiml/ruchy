fn chol(a: &[f64], n: usize) -> Vec<f64> {
    let mut l = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = 0.0;
            for k in 0..j { s += l[i * n + k] * l[j * n + k]; }
            l[i * n + j] = if i == j { (a[i * n + i] - s).sqrt() } else { (a[i * n + j] - s) / l[j * n + j] };
        }
    }
    l
}
fn main() {
    let a = vec![5.0,1.0,0.0,0.0, 1.0,5.0,1.0,0.0, 0.0,1.0,5.0,1.0, 0.0,0.0,1.0,5.0];
    let l = chol(&a, 4);
    println!("{:.6}", l[0] * l[5] * l[10] * l[15]);
}
