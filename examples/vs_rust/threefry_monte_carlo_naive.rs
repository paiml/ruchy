fn mix(mut x: u64) -> f64 {
    x ^= x >> 33; x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33; (x >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))
}
fn main() {
    let a = mix(1) * mix(1) + mix(2) * mix(2);
    let b = mix(5) * mix(5) + mix(6) * mix(6);
    println!("{:?}", a + b);
}
