fn main() {
    let mut acc = 0.0f64;
    let inv = 1.0 / ((1u64 << 53) as f64);
    for k in 0..6u64 {
        let u = (((9001u64 ^ (k + 10)).wrapping_mul(6364136223846793005).wrapping_add(1) >> 11) as f64) * inv;
        acc += u * u * u;
    }
    println!("{:.6}", acc / 6.0);
}
