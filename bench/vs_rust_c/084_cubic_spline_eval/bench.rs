fn main() {
    const KNOTS: usize = 12;
    let mut ky = [0.0f64; KNOTS];
    let mut alpha = [0.0f64; KNOTS];
    let mut ell = [0.0f64; KNOTS];
    let mut mu = [0.0f64; KNOTS];
    let mut z_vec = [0.0f64; KNOTS];
    let mut c_coef = [0.0f64; KNOTS];
    let mut b_coef = [0.0f64; KNOTS];
    let mut d_coef = [0.0f64; KNOTS];
    for i in 0..KNOTS {
        let u = i as f64 * 0.45;
        ky[i] = (u * u) / (1.0 + u) + 0.3 * ((i * 5 + 1) % 7) as f64;
    }
    for i in 1..(KNOTS - 1) {
        alpha[i] = 3.0 * (ky[i + 1] - ky[i]) - 3.0 * (ky[i] - ky[i - 1]);
    }
    ell[0] = 1.0;
    for i in 1..(KNOTS - 1) {
        let diag = 4.0 - mu[i - 1];
        ell[i] = if diag.abs() > 1e-12 { diag } else { 1.0 };
        mu[i] = 1.0 / ell[i];
        z_vec[i] = (alpha[i] - z_vec[i - 1]) / ell[i];
    }
    for rev in 1..KNOTS {
        let j = (KNOTS - 1) - rev;
        c_coef[j] = z_vec[j] - mu[j] * c_coef[j + 1];
        b_coef[j] = (ky[j + 1] - ky[j]) - (c_coef[j + 1] + 2.0 * c_coef[j]) / 3.0;
        d_coef[j] = (c_coef[j + 1] - c_coef[j]) / 3.0;
    }
    let mut spline_sum = 0.0f64;
    for q in 0..60usize {
        let xq = 0.1 + q as f64 * 0.18;
        let mut seg = 0usize;
        for s in 0..(KNOTS - 1) {
            if xq >= s as f64 {
                seg = s;
            }
        }
        let dx = xq - seg as f64;
        let yq = ky[seg] + dx * (b_coef[seg] + dx * (c_coef[seg] + dx * d_coef[seg]));
        spline_sum += yq;
    }
    println!("{:.1}", (spline_sum * 1000.0).round_ties_even());
}
