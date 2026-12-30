fn main() {
    let mut w = [0u32; 64];
    for i in 0..16usize {
        w[i] = ((i as u64).wrapping_mul(2654435761).wrapping_add(1013904223)) as u32;
    }
    for i in 16..64usize {
        let w15 = w[i - 15];
        let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
        let w2 = w[i - 2];
        let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let mut a: u32 = 0x6a09e667;
    let mut b: u32 = 0xbb67ae85;
    let mut c: u32 = 0x3c6ef372;
    let mut d: u32 = 0xa54ff53a;
    let mut e: u32 = 0x510e527f;
    let mut f: u32 = 0x9b05688c;
    let mut g: u32 = 0x1f83d9ab;
    let mut h: u32 = 0x5be0cd19;
    for r in 0..64usize {
        let k_r = 1116352408u32.wrapping_add((r as u32).wrapping_mul(39724107));
        let big_s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let t1 = h
            .wrapping_add(big_s1)
            .wrapping_add(ch)
            .wrapping_add(k_r)
            .wrapping_add(w[r]);
        let big_s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = big_s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    let h0 = 0x6a09e667u32.wrapping_add(a);
    let h1 = 0xbb67ae85u32.wrapping_add(b);
    let h2 = 0x3c6ef372u32.wrapping_add(c);
    let h3 = 0xa54ff53au32.wrapping_add(d);
    println!("{}", (h0 ^ h1) ^ (h2 ^ h3));
}
