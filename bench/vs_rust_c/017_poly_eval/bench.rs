fn horner_deg6(x: f64) -> f64 {
    let coeffs = [0.0625, -0.125, 0.25, -0.5, 0.75, -0.25, 1.0];
    coeffs.iter().fold(0.0f64, |acc, &c| acc * x + c)
}

fn main() {
    let mut integral = 0.0f64;
    for k in 0..512 {
        let pt = k as f64 * 0.00390625 - 1.0;
        integral += horner_deg6(pt);
    }
    println!("{:.1}", (integral * 1000.0).round());
}
