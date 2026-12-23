// Both sweeps of a round go over 64 elements at a time, the second one element behind.
fn step(from: &[f64], to: &mut [f64]) {
    for (out, w) in to.iter_mut().zip(from.windows(3)) {
        *out = (w[0] + w[1] + w[2]) * 0.3333333333333333;
    }
}

/// `a` to `b` and back, a block at a time.
fn round(a: &mut [f64], b: &mut [f64]) {
    let n = a.len();
    let mut lo = 1;
    while lo < n - 1 {
        let hi = (lo + 64).min(n - 1);
        step(&a[lo - 1..=hi], &mut b[lo..hi]);
        // `a` is one place behind; its last place waits for the last block.
        let (from, to) = (lo.max(2) - 1, if hi == n - 1 { hi } else { hi - 1 });
        step(&b[from - 1..=to], &mut a[from..to]);
        lo = hi;
    }
}

fn main() {
    let n = 1048576;
    let mut a = vec![0.0f64; n];
    let mut b = vec![0.0f64; n];
    let mut x = 1.0f64;
    for v in a.iter_mut() {
        *v = x;
        x = x * 0.5 + 0.375;
    }
    let mut acc = 0.0f64;
    for _ in 0..300 {
        round(&mut a, &mut b);
        acc += a[100];
    }
    println!("{acc:?}");
}
