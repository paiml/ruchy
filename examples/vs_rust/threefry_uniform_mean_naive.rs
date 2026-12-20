fn h(mut x: u64) -> f64 {
    x = x.wrapping_mul(0x9e3779b97f4a7c15);
    ((x ^ (x >> 32)) >> 11) as f64 / ((1u64 << 53) as f64)
}
fn main() { println!("{:?}", (h(7) + h(11) + h(13) + h(17)) * 0.25); }
