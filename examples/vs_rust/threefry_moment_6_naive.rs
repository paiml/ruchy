fn lcg(mut s: u64) -> f64 { s = s.wrapping_mul(6364136223846793005).wrapping_add(1); ((s >> 11) as f64) / ((1u64 << 53) as f64) }
fn main() {
    let mut acc = 0.0;
    for k in 0..6u64 { let u = lcg(9001 ^ (k + 10)); acc += u * u * u; }
    println!("{:.6}", acc / 6.0);
}
