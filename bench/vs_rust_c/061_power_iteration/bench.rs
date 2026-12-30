fn main() {
    let dim = 16usize;
    let mut mat = vec![0.0f64; dim * dim];
    for r in 0..dim {
        for c in 0..dim {
            let diff = r.abs_diff(c);
            let v = 1.0 / (diff + 1) as f64;
            mat[r * dim + c] = if r == c {
                v + (r % 5 + 2) as f64
            } else {
                v * 0.5
            };
        }
    }
    let mut eig_vec = vec![1.0f64; dim];
    let mut next_vec = vec![0.0f64; dim];
    let mut rayleigh = 0.0f64;
    for _ in 0..25 {
        for r in 0..dim {
            let mut s = 0.0f64;
            for c in 0..dim {
                s += mat[r * dim + c] * eig_vec[c];
            }
            next_vec[r] = s;
        }
        let norm_sq: f64 = next_vec.iter().map(|&x| x * x).sum();
        let inv_norm = 1.0 / norm_sq.sqrt();
        let mut rq = 0.0f64;
        for r in 0..dim {
            rq += eig_vec[r] * next_vec[r];
            eig_vec[r] = next_vec[r] * inv_norm;
        }
        rayleigh = rq;
    }
    println!("{:.1}", (rayleigh * 10000.0).round_ties_even());
}
