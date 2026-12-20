#[inline(always)]
fn s(p: f64, v: f64, k: f64, d: f64, dt: f64) -> f64 {
    let nv = (-k * p - d * v).mul_add(dt, v);
    nv.mul_add(dt, p).clamp(-5.0, 5.0) + nv * 0.1
}
fn main() { println!("{:?}", s(1.2, -0.4, 12.0, 1.5, 0.016) + s(-0.8, 0.6, 10.0, 1.2, 0.016)); }
