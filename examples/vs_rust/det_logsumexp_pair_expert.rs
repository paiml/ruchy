#[inline(always)]
fn lse3(a: f64, b: f64, c: f64) -> f64 {
    let m = a.max(b).max(c);
    m + ((a - m).exp() + (b - m).exp() + (c - m).exp()).ln()
}
fn main() { println!("{:?}", lse3(1.2, -0.5, 2.7) + lse3(10.0, 10.5, 9.8)); }
