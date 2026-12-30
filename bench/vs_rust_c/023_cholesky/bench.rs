fn main() {
    let n = 4usize;
    let a = [
        16.0f64, 4.0, 4.0, -4.0,
        4.0, 10.0, 4.0, 2.0,
        4.0, 4.0, 6.0, -2.0,
        -4.0, 2.0, -2.0, 4.0,
    ];
    let mut l = [0.0f64; 16];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= l[i * n + k] * l[j * n + k];
            }
            l[i * n + j] = if i == j { s.sqrt() } else { s / l[j * n + j] };
        }
    }
    let total: f64 = l.iter().sum();
    println!("{:.1}", (total * 1000.0).round());
}
