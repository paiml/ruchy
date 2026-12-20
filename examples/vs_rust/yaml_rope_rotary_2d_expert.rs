#[inline(always)]
fn r(a: f64, b: f64, th: f64) -> f64 {
    let (s, c) = th.sin_cos();
    a * (c + s) + b * (c - s)
}
fn main() { println!("{:?}", r(0.75, -0.25, 0.5) + r(0.4, 0.8, 1.25)); }
