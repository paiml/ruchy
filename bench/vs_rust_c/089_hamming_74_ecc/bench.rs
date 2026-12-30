fn main() {
    let mut bits = [0u64; 8];
    let mut recovered_sum = 0u64;
    let mut fixed_count = 0u64;
    for msg_id in 0..512u64 {
        let nibble = (msg_id * 11 + 5) % 16;
        let d1 = nibble % 2;
        let d2 = (nibble / 2) % 2;
        let d3 = (nibble / 4) % 2;
        let d4 = (nibble / 8) % 2;
        bits[1] = (d1 + d2 + d4) % 2;
        bits[2] = (d1 + d3 + d4) % 2;
        bits[3] = d1;
        bits[4] = (d2 + d3 + d4) % 2;
        bits[5] = d2;
        bits[6] = d3;
        bits[7] = d4;
        let err_pos = ((msg_id * 3 + 1) % 8) as usize;
        if err_pos >= 1 {
            bits[err_pos] = 1 - bits[err_pos];
        }
        let s1 = (bits[1] + bits[3] + bits[5] + bits[7]) % 2;
        let s2 = (bits[2] + bits[3] + bits[6] + bits[7]) % 2;
        let s4 = (bits[4] + bits[5] + bits[6] + bits[7]) % 2;
        let syndrome = (s1 + s2 * 2 + s4 * 4) as usize;
        if (1..=7).contains(&syndrome) {
            bits[syndrome] = 1 - bits[syndrome];
            fixed_count += 1;
        }
        let decoded = bits[3] + bits[5] * 2 + bits[6] * 4 + bits[7] * 8;
        recovered_sum += decoded * ((msg_id % 9) + 1);
    }
    println!("{}", recovered_sum * 1000 + fixed_count);
}
