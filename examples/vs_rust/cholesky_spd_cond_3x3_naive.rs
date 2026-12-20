fn chol3(a: &[f64]) -> Vec<f64> {
    let mut l = vec![0.0; 9];
    for i in 0..3 {
        for j in 0..=i {
            let mut s = 0.0;
            for k in 0..j { s += l[i * 3 + k] * l[j * 3 + k]; }
            l[i * 3 + j] = if i == j { (a[i * 3 + i] - s).sqrt() } else { (a[i * 3 + j] - s) / l[j * 3 + j] };
        }
    }
    l
}
fn main() {
    let a = vec![9.0, 1.5, 0.5, 1.5, 6.0, 1.0, 0.5, 1.0, 4.0];
    let l = chol3(&a);
    println!("{:.6}", (l[0] + l[4]) / (l[8] + 0.001));
}
