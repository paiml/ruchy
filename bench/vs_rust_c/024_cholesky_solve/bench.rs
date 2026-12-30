fn main() {
    let n = 3usize;
    let a = [9.0f64, 3.0, 0.0, 3.0, 5.0, 2.0, 0.0, 2.0, 5.0];
    let b = [15.0f64, 19.0, 19.0];
    let mut l = [0.0f64; 9];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= l[i * n + k] * l[j * n + k];
            }
            l[i * n + j] = if i == j { s.sqrt() } else { s / l[j * n + j] };
        }
    }
    let mut y = [0.0f64; 3];
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i * n + k] * y[k];
        }
        y[i] = s / l[i * n + i];
    }
    let mut x = [0.0f64; 3];
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in (i + 1)..n {
            s -= l[k * n + i] * x[k];
        }
        x[i] = s / l[i * n + i];
    }
    let total: f64 = x.iter().sum();
    println!("{:.1}", (total * 1000.0).round());
}
