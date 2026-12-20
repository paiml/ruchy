fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
fn cubic_bezier(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let a = lerp(p0, p1, t); let b = lerp(p1, p2, t); let c = lerp(p2, p3, t);
    lerp(lerp(a, b, t), lerp(b, c, t), t)
}
fn main() { println!("{:?}", cubic_bezier(0.0, 10.0, 20.0, 5.0, 0.25) + cubic_bezier(0.0, 10.0, 20.0, 5.0, 0.75)); }
