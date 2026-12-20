fn rotate(v: [f64; 2], th: f64) -> f64 {
    let (s, c) = th.sin_cos();
    (v[0] * c - v[1] * s) + (v[0] * s + v[1] * c)
}
fn main() { println!("{:?}", rotate([0.75, -0.25], 0.5) + rotate([0.4, 0.8], 1.25)); }
