fn main() {
    let inv = 1.0 / ((1u64 << 53) as f64);
    let (mut lo, mut hi) = (1.0f64, 0.0f64);
    for i in 0..8u64 {
        let x = (((777u64 ^ i).wrapping_mul(6364136223846793005).wrapping_add(1) >> 11) as f64) * inv;
        lo = lo.min(x); hi = hi.max(x);
    }
    println!("{:.6}", hi - lo);
}
