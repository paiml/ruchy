fn lse(xs: &[f64]) -> f64 {
    let m = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    m + xs.iter().map(|x| (x - m).exp()).sum::<f64>().ln()
}
fn main() { println!("{:?}", lse(&[1.2, -0.5, 2.7]) + lse(&[10.0, 10.5, 9.8])); }
