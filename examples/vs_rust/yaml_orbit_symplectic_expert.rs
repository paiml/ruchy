#[inline(always)]
fn step(rx: f64, ry: f64, vx: f64, vy: f64, dt: f64) -> f64 {
    let r2 = rx.mul_add(rx, ry * ry) + 0.01;
    let k = dt / (r2 * r2.sqrt());
    (vx - rx * k).mul_add(dt, rx).hypot((vy - ry * k).mul_add(dt, ry))
}
fn main() { println!("{:?}", step(1.0, 0.0, 0.0, 1.0, 0.05) + step(0.0, 1.5, -0.8, 0.0, 0.05)); }
