fn step(v: [f64; 2], a: [f64; 2], dt: f64) -> f64 {
    let nvx = ((v[0] + a[0] * dt) * 0.99).clamp(-12.0, 12.0);
    let nvy = ((v[1] + a[1] * dt) * 0.99).clamp(-12.0, 12.0);
    nvx.hypot(nvy)
}
fn main() { println!("{:.6}", step([3.0, -2.0], [4.5, 1.5], 0.016) + step([-1.5, 4.0], [-2.0, 3.0], 0.016)); }
