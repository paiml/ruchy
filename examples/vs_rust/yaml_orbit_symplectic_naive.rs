fn orbit_step(rx: f64, ry: f64, vx: f64, vy: f64, dt: f64) -> f64 {
    let r2 = rx * rx + ry * ry + 0.01;
    let inv_r3 = 1.0 / (r2 * r2.sqrt());
    let nvx = vx - rx * inv_r3 * dt;
    let nvy = vy - ry * inv_r3 * dt;
    (rx + nvx * dt).hypot(ry + nvy * dt)
}
fn main() { println!("{:?}", orbit_step(1.0, 0.0, 0.0, 1.0, 0.05) + orbit_step(0.0, 1.5, -0.8, 0.0, 0.05)); }
