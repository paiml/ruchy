fn shade(p: (f64, f64), r: f64) -> f64 {
    let t = (p.0.hypot(p.1) - r + 0.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn main() { println!("{:?}", shade((0.3, 0.4), 0.5) + shade((0.6, 0.8), 0.9)); }
