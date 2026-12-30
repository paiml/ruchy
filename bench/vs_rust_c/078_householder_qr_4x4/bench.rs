const N: usize = 4;

fn apply_reflector(rmat: &mut [f64; 16], vvec: &[f64; N], col: usize, scale: f64) {
    for j in col..N {
        let mut dot_vj = 0.0f64;
        for r in col..N {
            dot_vj += vvec[r] * rmat[r * N + j];
        }
        let coeff = scale * dot_vj;
        for r in col..N {
            rmat[r * N + j] -= coeff * vvec[r];
        }
    }
}

fn householder_col(rmat: &mut [f64; 16], vvec: &mut [f64; N], col: usize) {
    let mut norm_sq = 0.0f64;
    for r in col..N {
        let val = rmat[r * N + col];
        norm_sq += val * val;
    }
    let col_norm = norm_sq.sqrt();
    if col_norm <= 1e-12 {
        return;
    }
    let lead = rmat[col * N + col];
    let signed_norm = if lead >= 0.0 { -col_norm } else { col_norm };
    let mut v_sq = 0.0f64;
    for r in 0..N {
        vvec[r] = if r < col {
            0.0
        } else if r == col {
            lead - signed_norm
        } else {
            rmat[r * N + col]
        };
        v_sq += vvec[r] * vvec[r];
    }
    if v_sq > 1e-12 {
        apply_reflector(rmat, vvec, col, 2.0 / v_sq);
    }
}

fn main() {
    let mut qr_checksum = 0.0f64;
    let mut rmat = [0.0f64; 16];
    let mut vvec = [0.0f64; N];
    for case_id in 0..32usize {
        let offset = case_id as f64 * 0.07;
        for r in 0..N {
            for c in 0..N {
                let base = ((r * 3 + c * 5 + case_id) % 7 + 1) as f64 * 0.4;
                rmat[r * N + c] = if r == c { base + 2.5 + offset } else { base - 0.8 };
            }
        }
        for col in 0..3 {
            householder_col(&mut rmat, &mut vvec, col);
        }
        for d in 0..N {
            qr_checksum += rmat[d * N + d].abs();
        }
    }
    println!("{:.1}", (qr_checksum * 1000.0).round_ties_even());
}
