fn step(from: &[f64], to: &mut [f64]) {
    let n = from.len();
    for (out, w) in to[1..n - 1].iter_mut().zip(from.windows(3)) {
        *out = (w[0] + w[1] + w[2]) * 0.3333333333333333;
    }
}

fn main() {
    let n = 32768;
    let mut a = vec![0.0f64; n];
    let mut b = vec![0.0f64; n];
    let mut x = 1.0f64;
    for v in a.iter_mut() {
        *v = x;
        x = x * 0.5 + 0.375;
    }
    let mut acc = 0.0f64;
    for _ in 0..10000 {
        step(&a, &mut b);
        step(&b, &mut a);
        acc += a[100];
    }
    println!("{acc:?}");
}
