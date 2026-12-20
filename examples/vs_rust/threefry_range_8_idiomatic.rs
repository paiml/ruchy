fn lcg(s: u64) -> f64 { ((s.wrapping_mul(6364136223846793005).wrapping_add(1) >> 11) as f64) / ((1u64 << 53) as f64) }
fn main() {
    let vals: Vec<f64> = (0..8u64).map(|i| lcg(777 ^ i)).collect();
    let lo = vals.iter().copied().fold(1.0f64, f64::min);
    let hi = vals.iter().copied().fold(0.0f64, f64::max);
    println!("{:.6}", hi - lo);
}
