fn superblock_q4k_dot(
    qs: &[u8],
    scales: &[u8],
    mins: &[u8],
    xs: &[f64],
    d: f64,
    dmin: f64,
) -> f64 {
    let mut super_acc = 0.0f64;
    for sub in 0..8 {
        let sc = d * scales[sub] as f64;
        let mn = dmin * mins[sub] as f64;
        let base = sub * 32;
        let mut sub_sum = 0.0f64;
        for elem in 0..32 {
            let deq = sc * qs[base + elem] as f64 - mn;
            sub_sum += deq * xs[base + elem];
        }
        super_acc += sub_sum;
    }
    super_acc
}

fn main() {
    let mut grand = 0.0f64;
    for sb in 0..4usize {
        let mut qs = [0u8; 256];
        let mut scales = [0u8; 8];
        let mut mins = [0u8; 8];
        let mut xs = [0.0f64; 256];
        for sub in 0..8 {
            scales[sub] = ((sb * 13 + sub * 5 + 3) % 64) as u8;
            mins[sub] = ((sb * 7 + sub * 3 + 1) % 32) as u8;
        }
        for idx in 0..256 {
            qs[idx] = ((sb * 31 + idx * 11 + 5) % 16) as u8;
            xs[idx] = ((sb * 17 + idx * 7 + 2) % 41) as f64 * 0.0625 - 1.25;
        }
        let d = 0.015625 * (sb + 2) as f64;
        let dmin = 0.0078125 * (sb + 1) as f64;
        grand += superblock_q4k_dot(&qs, &scales, &mins, &xs, d, dmin);
    }
    println!("{:.1}", (grand * 256.0).round_ties_even());
}
