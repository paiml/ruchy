fn bezier(p: [f64; 4], t: f64) -> f64 {
    let u = 1.0 - t;
    u*u*u*p[0] + 3.0*u*u*t*p[1] + 3.0*u*t*t*p[2] + t*t*t*p[3]
}
fn main() { println!("{:?}", bezier([0.0, 10.0, 20.0, 5.0], 0.25) + bezier([0.0, 10.0, 20.0, 5.0], 0.75)); }
