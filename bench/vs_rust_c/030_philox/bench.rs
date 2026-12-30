fn philox4x32_10(key: [u32; 2], mut c: [u32; 4]) -> [u32; 4] {
    const M0: u64 = 0xD251_1F53;
    const M1: u64 = 0xCD9E_8D57;
    const W0: u32 = 0x9E37_79B9;
    const W1: u32 = 0xBB67_AE85;
    let (mut rk0, mut rk1) = (key[0], key[1]);
    for r in 0..10 {
        let p0 = M0.wrapping_mul(u64::from(c[0]));
        let p1 = M1.wrapping_mul(u64::from(c[2]));
        let (hi0, lo0) = ((p0 >> 32) as u32, p0 as u32);
        let (hi1, lo1) = ((p1 >> 32) as u32, p1 as u32);
        c = [hi1 ^ c[1] ^ rk0, lo1, hi0 ^ c[3] ^ rk1, lo0];
        if r < 9 {
            rk0 = rk0.wrapping_add(W0);
            rk1 = rk1.wrapping_add(W1);
        }
    }
    c
}

fn main() {
    let mut acc = 0u64;
    for step in 0..32u32 {
        let lane = philox4x32_10([12345, 67890], [step, 0, 0, 1]);
        acc = acc.wrapping_add(u64::from(lane[0]).wrapping_add(u64::from(lane[3])));
    }
    println!("{acc}");
}
