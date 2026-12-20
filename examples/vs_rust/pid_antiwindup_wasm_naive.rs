fn pid_step(err: f64, prev: f64, integ: f64, dt: f64) -> f64 {
    let ni = (integ + err * dt).clamp(-50.0, 50.0);
    let deriv = (err - prev) / dt;
    (2.0 * err + 0.5 * ni + 0.1 * deriv).clamp(-100.0, 100.0)
}
fn main() {
    println!("{:?}", pid_step(12.0, 10.0, 4.0, 0.02) + pid_step(-3.5, 1.0, 2.0, 0.02));
}
