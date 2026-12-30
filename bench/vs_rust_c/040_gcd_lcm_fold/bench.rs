fn euclid_gcd(mut x: u64, mut y: u64) -> u64 {
    while y != 0 {
        let rem = x % y;
        x = y;
        y = rem;
    }
    x
}

fn main() {
    let mut total = 0u64;
    for i in 1..120u64 {
        let p = i * 17 + 13;
        let q = i * 11 + 7;
        let g = euclid_gcd(p, q);
        let lcm = (p / g) * q;
        total += g + (lcm % 10007);
    }
    println!("{total}");
}
