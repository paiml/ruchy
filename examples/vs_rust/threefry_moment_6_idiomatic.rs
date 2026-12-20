fn lcg(s: u64) -> f64 { ((s.wrapping_mul(6364136223846793005).wrapping_add(1) >> 11) as f64) / ((1u64 << 53) as f64) }
fn main() {
    let mean: f64 = (0..6u64).map(|k| { let u = lcg(9001 ^ (k + 10)); u * u * u }).sum::<f64>() / 6.0;
    println!("{mean:.6}");
}
