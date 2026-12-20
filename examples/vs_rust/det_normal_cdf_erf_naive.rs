fn erf_approx(x: f64) -> f64 {
    let s = x.signum(); let ax = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let y = 1.0 - (((((1.061405429*t - 1.453152027)*t) + 1.421413741)*t - 0.284496736)*t + 0.254829592)*t*(-ax*ax).exp();
    s * y
}
fn cdf(z: f64) -> f64 { 0.5 * (1.0 + erf_approx(z / 2.0_f64.sqrt())) }
fn main() { println!("{:?}", cdf(1.0) + cdf(-0.5) + cdf(1.96)); }
