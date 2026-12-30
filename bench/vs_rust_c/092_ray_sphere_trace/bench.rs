const NS: usize = 4;

fn trace_ray(
    dx: f64,
    dy: f64,
    dz: f64,
    scx: &[f64; NS],
    scy: &[f64; NS],
    scz: &[f64; NS],
    srad: &[f64; NS],
) -> (usize, f64) {
    let mut best_t = 1000.0f64;
    let mut hit_id = 99usize;
    for s in 0..NS {
        let ocx = -scx[s];
        let ocy = -scy[s];
        let ocz = -4.5 - scz[s];
        let b_dot = ocx * dx + ocy * dy + ocz * dz;
        let c_val = ocx * ocx + ocy * ocy + ocz * ocz - srad[s] * srad[s];
        let disc = b_dot * b_dot - c_val;
        if disc > 0.0 {
            let t_hit = -b_dot - disc.sqrt();
            if t_hit > 0.01 && t_hit < best_t {
                best_t = t_hit;
                hit_id = s;
            }
        }
    }
    (hit_id, best_t)
}

fn main() {
    let scx = [-0.85f64, 0.95, 0.05, -0.15];
    let scy = [0.35f64, -0.25, 0.85, -0.95];
    let scz = [0.4f64, 0.9, 1.4, 0.7];
    let srad = [0.75f64, 0.85, 0.65, 0.6];
    let lx = 0.5773502691896257f64;
    let ly = 0.5773502691896257f64;
    let lz = -0.5773502691896257f64;
    let mut radiance = 0.0f64;
    for py in 0..16usize {
        for px in 0..16usize {
            let dx0 = (px as f64 - 7.5) * 0.22;
            let dy0 = (py as f64 - 7.5) * 0.22;
            let dz0 = 3.0;
            let rlen = (dx0 * dx0 + dy0 * dy0 + dz0 * dz0).sqrt();
            let (dx, dy, dz) = (dx0 / rlen, dy0 / rlen, dz0 / rlen);
            let (hit_id, best_t) = trace_ray(dx, dy, dz, &scx, &scy, &scz, &srad);
            if hit_id < NS {
                let inv_r = 1.0 / srad[hit_id];
                let nx = (dx * best_t - scx[hit_id]) * inv_r;
                let ny = (dy * best_t - scy[hit_id]) * inv_r;
                let nz = (-4.5 + dz * best_t - scz[hit_id]) * inv_r;
                let ndl = nx * lx + ny * ly + nz * lz;
                let shade = if ndl > 0.0 { ndl } else { 0.0 };
                radiance += 0.15 + shade * 0.85;
            } else {
                radiance += 0.02;
            }
        }
    }
    println!("{:.1}", (radiance * 1000.0).round_ties_even());
}
