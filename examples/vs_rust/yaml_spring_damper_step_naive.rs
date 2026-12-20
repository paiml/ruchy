fn spring_step(pos: f64, vel: f64, k: f64, damp: f64, dt: f64) -> f64 {
    let nvel = vel + (-k * pos - damp * vel) * dt;
    (pos + nvel * dt).clamp(-5.0, 5.0) + nvel * 0.1
}
fn main() { println!("{:?}", spring_step(1.2, -0.4, 12.0, 1.5, 0.016) + spring_step(-0.8, 0.6, 10.0, 1.2, 0.016)); }
