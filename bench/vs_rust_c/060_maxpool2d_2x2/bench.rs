fn main() {
    let dim = 24usize;
    let pool_dim = dim / 2;
    let mut fmap = vec![0.0f64; dim * dim];
    for r in 0..dim {
        for c in 0..dim {
            fmap[r * dim + c] = ((r * 29 + c * 17 + 11) % 53) as f64 * 0.125 - 3.0;
        }
    }
    let mut pooled_sum = 0.0f64;
    let mut pooled_peak = -1000.0f64;
    for pr in 0..pool_dim {
        for pc in 0..pool_dim {
            let r0 = pr * 2;
            let c0 = pc * 2;
            let a = fmap[r0 * dim + c0];
            let b = fmap[r0 * dim + c0 + 1];
            let d = fmap[(r0 + 1) * dim + c0];
            let e = fmap[(r0 + 1) * dim + c0 + 1];
            let m = a.max(b).max(d.max(e));
            pooled_sum += m;
            pooled_peak = pooled_peak.max(m);
        }
    }
    println!("{:.1}", ((pooled_sum + pooled_peak * 10.0) * 64.0).round_ties_even());
}
