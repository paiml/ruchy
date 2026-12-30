fn affine_quant_l1(arr: &[f64]) -> f64 {
    let mut lo = arr[0];
    let mut hi = arr[0];
    for &x in &arr[1..] {
        lo = lo.min(x);
        hi = hi.max(x);
    }
    let span = hi - lo;
    let delta = if span > 0.0 { span / 255.0 } else { 1.0 };
    let zp = (-lo / delta).round_ties_even().clamp(0.0, 255.0);
    let mut l1 = 0.0f64;
    for &x in arr {
        let u8_q = (x / delta + zp).round_ties_even().clamp(0.0, 255.0);
        let deq = (u8_q - zp) * delta;
        l1 += (x - deq).abs();
    }
    l1 + zp * 0.01
}

fn main() {
    let n = 128usize;
    let mut total_l1 = 0.0f64;
    for trial in 0..12usize {
        let shift = trial as f64 * 0.3125 - 1.17;
        let buf: Vec<f64> = (0..n)
            .map(|i| ((trial * 29 + i * 17 + 3) % 101) as f64 * 0.0625 + shift + 0.0013)
            .collect();
        total_l1 += affine_quant_l1(&buf);
    }
    println!("{:.1}", (total_l1 * 1000.0).round_ties_even());
}
