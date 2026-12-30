fn decode_fp16(bits: u16) -> f64 {
    let sign_bit = (bits >> 15) & 1;
    let exp_field = (bits >> 10) & 0x1f;
    let mant_field = bits & 0x3ff;
    let mag = if exp_field == 31 {
        0.0
    } else if exp_field == 0 {
        (mant_field as f64) * 2.0f64.powf(-24.0)
    } else {
        let e_unbiased = exp_field as f64 - 15.0;
        (1.0 + mant_field as f64 / 1024.0) * 2.0f64.powf(e_unbiased)
    };
    if sign_bit == 1 { -mag } else { mag }
}

fn main() {
    let mut total_decoded = 0.0f64;
    for sample in 0..512usize {
        let s = (sample / 256) % 2;
        let e = (sample * 5 + 3) % 20;
        let m = (sample * 73 + 19) % 1024;
        let half_bits = (s * 32768 + e * 1024 + m) as u16;
        total_decoded += decode_fp16(half_bits);
    }
    println!("{:.1}", (total_decoded * 64.0).round_ties_even());
}
