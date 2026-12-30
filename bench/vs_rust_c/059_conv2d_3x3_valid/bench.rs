fn main() {
    let side = 16usize;
    let out_side = side - 2;
    let mut img = vec![0.0f64; side * side];
    for y in 0..side {
        for x in 0..side {
            img[y * side + x] = ((y * 19 + x * 13 + 7) % 37) as f64 * 0.25 - 4.0;
        }
    }
    let kern = [-1.0f64, 0.0, 1.0, -2.0, 0.0, 2.0, -1.0, 0.0, 1.0];
    let mut feat_sum = 0.0f64;
    for oy in 0..out_side {
        for ox in 0..out_side {
            let mut conv_acc = 0.0f64;
            for ky in 0..3 {
                for kx in 0..3 {
                    conv_acc += img[(oy + ky) * side + (ox + kx)] * kern[ky * 3 + kx];
                }
            }
            feat_sum += conv_acc.max(0.0);
        }
    }
    println!("{:.1}", (feat_sum * 16.0).round_ties_even());
}
