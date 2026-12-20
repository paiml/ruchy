#[inline(always)]
fn bez(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let u = 1.0 - t;
    ((u * p0 + 3.0 * t * p1) * u + 3.0 * t * t * p2) * u + t * t * t * p3
}
fn main() { println!("{:?}", bez(0.0, 10.0, 20.0, 5.0, 0.25) + bez(0.0, 10.0, 20.0, 5.0, 0.75)); }
