#[inline(always)]
fn pid(e: f64, p: f64, i: f64, dt: f64) -> f64 {
    let ni = e.mul_add(dt, i).clamp(-50.0, 50.0);
    (2.0 * e + 0.5 * ni + 0.1 * (e - p) / dt).clamp(-100.0, 100.0)
}
fn main() { println!("{:?}", pid(12.0, 10.0, 4.0, 0.02) + pid(-3.5, 1.0, 2.0, 0.02)); }
