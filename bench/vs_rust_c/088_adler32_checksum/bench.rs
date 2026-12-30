fn main() {
    const MOD_ADLER: u32 = 65521;
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for idx in 0..4096u32 {
        let octet = (idx * 131 + (idx / 16) * 29 + 17) % 256;
        s1 = (s1 + octet) % MOD_ADLER;
        s2 = (s2 + s1) % MOD_ADLER;
    }
    println!("{}", (s2 << 16) | s1);
}
