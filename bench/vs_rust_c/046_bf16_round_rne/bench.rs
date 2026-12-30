fn round_bf16_rne(bits32: u32) -> u32 {
    let upper16 = (bits32 >> 16) & 0xffff;
    if (upper16 & 0x7fff) >= 0x7f80 {
        return upper16;
    }
    let lsb = upper16 & 1;
    let round_bias = 0x7fffu32 + lsb;
    (bits32.wrapping_add(round_bias) >> 16) & 0xffff
}

fn main() {
    let mut digest = 0u64;
    for item in 0..1024u64 {
        let hi = (item * 131 + 17) % 32000;
        let lo = (item * 4099 + 32768) % 65536;
        let word = ((hi << 16) | lo) as u32;
        let bf = round_bf16_rne(word) as u64;
        digest = (digest + bf * (item % 17 + 1)) % 1_000_000_007;
    }
    println!("{digest}");
}
