fn cdf(z: f64) -> f64 {
    let x = z / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let p = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    0.5 * (1.0 + x.signum() * (1.0 - p * (-x * x).exp()))
}
fn main() {
    let s: f64 = [1.0_f64, -0.5, 1.96].iter().copied().map(cdf).sum();
    println!("{s:?}");
}
