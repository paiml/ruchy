fn dot(a: &[f64], b: &[f64], start: f64) -> f64 {
    let mut s = [start, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    for (x, y) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for k in 0..8 {
            s[k] += x[k] * y[k];
        }
    }
    ((s[0] + s[1]) + (s[2] + s[3])) + ((s[4] + s[5]) + (s[6] + s[7]))
}

fn main() {
    let n = 1048576;
    let mut a = vec![0.0f64; n];
    let mut b = vec![0.0f64; n];
    let mut x = 1.0f64;
    for i in 0..n {
        a[i] = x;
        b[i] = 2.0 - x;
        x = x * 0.5 + 0.375;
    }
    let mut acc = 0.0f64;
    for _ in 0..1500 {
        acc = dot(&a, &b, acc);
    }
    println!("{acc:?}");
}
