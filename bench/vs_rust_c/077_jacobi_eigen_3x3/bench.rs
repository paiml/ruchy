fn jacobi_rotate(a: &mut [f64; 9], p: usize, q: usize) {
    let apq = a[p * 3 + q];
    if apq.abs() > 1e-12 {
        let app = a[p * 3 + p];
        let aqq = a[q * 3 + q];
        let tau = (aqq - app) / (2.0 * apq);
        let root = (1.0 + tau * tau).sqrt();
        let t_rot = if tau >= 0.0 {
            1.0 / (tau + root)
        } else {
            -1.0 / (root - tau)
        };
        let cos_t = 1.0 / (1.0 + t_rot * t_rot).sqrt();
        let sin_t = t_rot * cos_t;
        let r_idx = 3 - p - q;
        let arp = a[r_idx * 3 + p];
        let arq = a[r_idx * 3 + q];
        a[p * 3 + p] = app - t_rot * apq;
        a[q * 3 + q] = aqq + t_rot * apq;
        a[p * 3 + q] = 0.0;
        a[q * 3 + p] = 0.0;
        let new_rp = cos_t * arp - sin_t * arq;
        let new_rq = sin_t * arp + cos_t * arq;
        a[r_idx * 3 + p] = new_rp;
        a[p * 3 + r_idx] = new_rp;
        a[r_idx * 3 + q] = new_rq;
        a[q * 3 + r_idx] = new_rq;
    }
}

fn main() {
    let mut eig_total = 0.0f64;
    for trial in 0..40 {
        let shift = trial as f64 * 0.13;
        let mut sym = [0.0f64; 9];
        sym[0] = 4.5 + shift;
        sym[1] = 1.25 - shift * 0.02;
        sym[2] = 0.75 + shift * 0.01;
        sym[3] = sym[1];
        sym[4] = 3.2 + shift * 0.5;
        sym[5] = 0.9 - shift * 0.015;
        sym[6] = sym[2];
        sym[7] = sym[5];
        sym[8] = 2.4 + shift * 0.25;
        for _ in 0..10 {
            jacobi_rotate(&mut sym, 0, 1);
            jacobi_rotate(&mut sym, 0, 2);
            jacobi_rotate(&mut sym, 1, 2);
        }
        let e0 = sym[0];
        let e1 = sym[4];
        let e2 = sym[8];
        let hi = e0.max(e1).max(e2);
        eig_total += e0 * e0 + e1 * e1 + e2 * e2 + hi * 3.0;
    }
    println!("{:.1}", (eig_total * 100.0).round_ties_even());
}
