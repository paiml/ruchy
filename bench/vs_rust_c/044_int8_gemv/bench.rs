fn main() {
    let rows = 64usize;
    let cols = 64usize;
    let mut w_mat = vec![0i64; rows * cols];
    let mut x_vec = vec![0i64; cols];
    let mut row_scales = vec![0.0f64; rows];
    for c in 0..cols {
        x_vec[c] = ((c * 13 + 5) % 25) as i64 - 12;
    }
    for r in 0..rows {
        row_scales[r] = ((r * 7 + 3) % 15 + 1) as f64 * 0.00390625;
        for c in 0..cols {
            w_mat[r * cols + c] = ((r * 17 + c * 29 + 11) % 127) as i64 - 63;
        }
    }
    let mut checksum = 0.0f64;
    for r in 0..rows {
        let mut acc_i32 = 0i64;
        for c in 0..cols {
            acc_i32 += w_mat[r * cols + c] * x_vec[c];
        }
        let bias = (r % 9) as f64 * 0.25 - 1.0;
        checksum += acc_i32 as f64 * row_scales[r] + bias;
    }
    println!("{:.1}", (checksum * 256.0).round_ties_even());
}
