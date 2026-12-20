fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn main() {
    let a = smoothstep(-0.5, 0.5, 0.3_f64.hypot(0.4) - 0.5);
    let b = smoothstep(-0.5, 0.5, 0.6_f64.hypot(0.8) - 0.9);
    println!("{:?}", a + b);
}
