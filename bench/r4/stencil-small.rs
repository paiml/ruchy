// The sweep is a call: written into `main`, `rustc` 1.100 makes it 8% slower.
const N: usize = 32768;

#[inline(never)]
fn sweep(from: &[f64], to: &mut [f64]) {
    let (left, here, right) = (&from[..N - 2], &from[1..N - 1], &from[2..N]);
    for i in 0..N - 2 {
        to[i + 1] = (left[i] + here[i] + right[i]) * 0.3333333333333333;
    }
}

fn main() {
    let mut a = vec![0.0f64; N];
    let mut b = a.clone();
    let mut x = 1.0f64;
    for v in a.iter_mut() {
        *v = x;
        x = x * 0.5 + 0.375;
    }
    let mut acc = 0.0f64;
    for _ in 0..10000 {
        sweep(&a, &mut b);
        sweep(&b, &mut a);
        acc += a[100];
    }
    println!("{acc:?}");
}
