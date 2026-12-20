#[inline(always)]
fn step_y(y: f64, vy: f64, dt: f64) -> f64 {
    (y + vy * dt - 4.905 * dt * dt).clamp(0.0, 1000.0)
}
fn main() {
    let y1 = step_y(10.0, 25.0, 0.016);
    let y2 = step_y(y1, 24.84304, 0.016);
    println!("{y2:?}");
}
