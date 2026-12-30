const DIM: usize = 16;

fn build_spd_system(spd: &mut [f64; DIM * DIM], rhs: &mut [f64; DIM]) {
    for row in 0..DIM {
        rhs[row] = ((row * 5 + 3) % 11 + 1) as f64 * 0.25;
        for col in 0..DIM {
            let gap = row.abs_diff(col);
            if row == col {
                spd[row * DIM + col] = 6.0 + (row % 4) as f64 * 0.5;
            } else if gap <= 3 {
                spd[row * DIM + col] = 0.35 / gap as f64;
            }
        }
    }
}

fn matvec(spd: &[f64; DIM * DIM], dir: &[f64; DIM], ap: &mut [f64; DIM]) {
    for r in 0..DIM {
        let mut acc = 0.0f64;
        for c in 0..DIM {
            acc += spd[r * DIM + c] * dir[c];
        }
        ap[r] = acc;
    }
}

fn cg_step(
    spd: &[f64; DIM * DIM],
    sol: &mut [f64; DIM],
    res: &mut [f64; DIM],
    dir: &mut [f64; DIM],
    ap: &mut [f64; DIM],
    rr_old: f64,
) -> f64 {
    matvec(spd, dir, ap);
    let mut pap = 0.0f64;
    for i in 0..DIM {
        pap += dir[i] * ap[i];
    }
    let alpha = if pap > 1e-12 { rr_old / pap } else { 0.0 };
    let mut rr_new = 0.0f64;
    for i in 0..DIM {
        sol[i] += alpha * dir[i];
        res[i] -= alpha * ap[i];
        rr_new += res[i] * res[i];
    }
    let beta = if rr_old > 1e-12 { rr_new / rr_old } else { 0.0 };
    for i in 0..DIM {
        dir[i] = res[i] + beta * dir[i];
    }
    rr_new
}

fn main() {
    let mut spd = [0.0f64; DIM * DIM];
    let mut rhs = [0.0f64; DIM];
    build_spd_system(&mut spd, &mut rhs);
    let mut sol = [0.0f64; DIM];
    let mut res = rhs;
    let mut dir = rhs;
    let mut ap = [0.0f64; DIM];
    let mut rr_old = 0.0f64;
    for &v in &rhs {
        rr_old += v * v;
    }
    for _ in 0..20 {
        rr_old = cg_step(&spd, &mut sol, &mut res, &mut dir, &mut ap, rr_old);
    }
    let mut x_sum = 0.0f64;
    for (i, &v) in sol.iter().enumerate() {
        x_sum += v * (i + 1) as f64;
    }
    println!("{:.1}", (x_sum * 10000.0).round_ties_even());
}
