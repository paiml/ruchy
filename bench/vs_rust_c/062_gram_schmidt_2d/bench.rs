fn main() {
    let n_vecs = 8usize;
    let vec_len = 16usize;
    let mut basis = vec![0.0f64; n_vecs * vec_len];
    for v in 0..n_vecs {
        for i in 0..vec_len {
            let diag = if v == i { 2.5 } else { 0.0 };
            basis[v * vec_len + i] = ((v * 13 + i * 7 + 3) % 19) as f64 * 0.1 + diag;
        }
    }
    let mut diag_r_sum = 0.0f64;
    for k in 0..n_vecs {
        for prev in 0..k {
            let mut proj = 0.0f64;
            for i in 0..vec_len {
                proj += basis[prev * vec_len + i] * basis[k * vec_len + i];
            }
            for i in 0..vec_len {
                basis[k * vec_len + i] -= proj * basis[prev * vec_len + i];
            }
        }
        let mut n2 = 0.0f64;
        for i in 0..vec_len {
            let x = basis[k * vec_len + i];
            n2 += x * x;
        }
        let r_kk = n2.sqrt();
        diag_r_sum += r_kk;
        if r_kk > 1.0e-12 {
            for i in 0..vec_len {
                basis[k * vec_len + i] /= r_kk;
            }
        }
    }
    println!("{:.1}", (diag_r_sum * 10000.0).round_ties_even());
}
