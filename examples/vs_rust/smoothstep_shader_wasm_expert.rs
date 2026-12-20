#[inline(always)]
fn s(x: f64, y: f64, r: f64) -> f64 {
    let t = (x.hypot(y) - r + 0.5).clamp(0.0, 1.0);
    t * t * (-2.0_f64).mul_add(t, 3.0)
}
fn main() { println!("{:?}", s(0.3, 0.4, 0.5) + s(0.6, 0.8, 0.9)); }
