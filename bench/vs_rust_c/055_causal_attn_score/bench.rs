fn main() {
    const SEQ: usize = 16;
    const D_HEAD: usize = 16;
    let inv_sqrt_d = 1.0 / (D_HEAD as f64).sqrt();
    let mut q_mat = [0.0f64; SEQ * D_HEAD];
    let mut k_mat = [0.0f64; SEQ * D_HEAD];
    let mut v_mat = [0.0f64; SEQ * D_HEAD];
    for t in 0..SEQ {
        for d in 0..D_HEAD {
            q_mat[t * D_HEAD + d] = ((t * 11 + d * 5 + 1) % 23) as f64 * 0.1 - 1.1;
            k_mat[t * D_HEAD + d] = ((t * 7 + d * 13 + 3) % 19) as f64 * 0.1 - 0.9;
            v_mat[t * D_HEAD + d] = ((t * 17 + d * 3 + 5) % 29) as f64 * 0.1 - 1.4;
        }
    }
    let mut attn_checksum = 0.0f64;
    let mut row_scores = [0.0f64; SEQ];
    for qi in 0..SEQ {
        let mut row_max = -1_000_000.0f64;
        for ki in 0..=qi {
            let mut dot_qk = 0.0f64;
            for d in 0..D_HEAD {
                dot_qk += q_mat[qi * D_HEAD + d] * k_mat[ki * D_HEAD + d];
            }
            let sc = dot_qk * inv_sqrt_d;
            row_scores[ki] = sc;
            row_max = row_max.max(sc);
        }
        let mut z_sum = 0.0f64;
        for ki in 0..=qi {
            let w = (row_scores[ki] - row_max).exp();
            row_scores[ki] = w;
            z_sum += w;
        }
        for d in 0..D_HEAD {
            let mut ctx = 0.0f64;
            for ki in 0..=qi {
                ctx += (row_scores[ki] / z_sum) * v_mat[ki * D_HEAD + d];
            }
            attn_checksum += ctx * ((qi + d) % 5 + 1) as f64;
        }
    }
    println!("{:.1}", (attn_checksum * 1000.0).round_ties_even());
}
