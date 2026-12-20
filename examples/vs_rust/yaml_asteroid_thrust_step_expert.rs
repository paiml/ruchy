fn step(vx: f64, vy: f64, ax: f64, ay: f64, dt: f64) -> f64 {
    let nvx = ((vx + ax * dt) * 0.99).max(-12.0).min(12.0);
    let nvy = ((vy + ay * dt) * 0.99).max(-12.0).min(12.0);
    (nvx * nvx + nvy * nvy).sqrt()
}
fn main() { println!("{:.6}", step(3.0, -2.0, 4.5, 1.5, 0.016) + step(-1.5, 4.0, -2.0, 3.0, 0.016)); }
