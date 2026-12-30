fn pack_nibbles(lo: usize, hi: usize) -> u8 {
    ((lo & 0x0f) | ((hi & 0x0f) << 4)) as u8
}

fn unpack_lo(byte_val: u8) -> f64 {
    (byte_val & 0x0f) as f64 - 8.0
}

fn unpack_hi(byte_val: u8) -> f64 {
    ((byte_val >> 4) & 0x0f) as f64 - 8.0
}

fn main() {
    let half_len = 512usize;
    let mut packed = vec![0u8; half_len];
    let mut acts = vec![0.0f64; half_len * 2];
    for pair in 0..half_len {
        let q_lo = (pair * 7 + 3) % 16;
        let q_hi = (pair * 11 + 5) % 16;
        packed[pair] = pack_nibbles(q_lo, q_hi);
        acts[pair * 2] = ((pair * 13 + 1) % 23) as f64 * 0.125 - 1.0;
        acts[pair * 2 + 1] = ((pair * 17 + 9) % 29) as f64 * 0.125 - 1.25;
    }
    let mut dot_sum = 0.0f64;
    for pair in 0..half_len {
        let blk_scale = 0.0625 * ((pair / 16) % 7 + 1) as f64;
        let w_lo = unpack_lo(packed[pair]) * blk_scale;
        let w_hi = unpack_hi(packed[pair]) * blk_scale;
        dot_sum += w_lo * acts[pair * 2] + w_hi * acts[pair * 2 + 1];
    }
    println!("{:.1}", (dot_sum * 1024.0).round_ties_even());
}
