fn main() {
    let mut hash: u64 = 14695981039346656037;
    let fnv_prime: u64 = 1099511628211;
    for pos in 0..256u64 {
        let octet = (pos * 47 + 19) & 0xff;
        hash ^= octet;
        hash = hash.wrapping_mul(fnv_prime);
    }
    println!("{hash}");
}
