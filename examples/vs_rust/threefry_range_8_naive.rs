fn lcg(s: u64) -> f64 { ((s.wrapping_mul(6364136223846793005).wrapping_add(1) >> 11) as f64) / ((1u64 << 53) as f64) }
fn main() {
    let (mut lo, mut hi) = (1.0f64, 0.0f64);
    for i in 0..8u64 { let x = lcg(777 ^ i); if x < lo { lo = x; } if x > hi { hi = x; } }
    println!("{:.6}", hi - lo);
}
