fn rosen_obj(px: f64, py: f64) -> f64 {
    let t1 = 1.0 - px;
    let t2 = py - px * px;
    t1 * t1 + 10.0 * t2 * t2
}

fn main() {
    let mut vx = [-1.2f64, -0.5, -0.9];
    let mut vy = [1.0f64, 1.4, 0.3];
    let mut vf = [0.0f64; 3];
    for k in 0..3 {
        vf[k] = rosen_obj(vx[k], vy[k]);
    }
    for _ in 0..60 {
        let mut best = 0usize;
        let mut worst = 0usize;
        for k in 1..3 {
            if vf[k] < vf[best] {
                best = k;
            }
            if vf[k] >= vf[worst] {
                worst = k;
            }
        }
        let mid = 3 - best - worst;
        let cx = 0.5 * (vx[best] + vx[mid]);
        let cy = 0.5 * (vy[best] + vy[mid]);
        let rx = cx + (cx - vx[worst]);
        let ry = cy + (cy - vy[worst]);
        let rf = rosen_obj(rx, ry);
        if rf < vf[best] {
            let ex = cx + 2.0 * (rx - cx);
            let ey = cy + 2.0 * (ry - cy);
            let ef = rosen_obj(ex, ey);
            if ef < rf {
                vx[worst] = ex;
                vy[worst] = ey;
                vf[worst] = ef;
            } else {
                vx[worst] = rx;
                vy[worst] = ry;
                vf[worst] = rf;
            }
        } else if rf < vf[mid] {
            vx[worst] = rx;
            vy[worst] = ry;
            vf[worst] = rf;
        } else {
            let kx = cx + 0.5 * (vx[worst] - cx);
            let ky = cy + 0.5 * (vy[worst] - cy);
            let kf = rosen_obj(kx, ky);
            if kf < vf[worst] {
                vx[worst] = kx;
                vy[worst] = ky;
                vf[worst] = kf;
            } else {
                vx[mid] = vx[best] + 0.5 * (vx[mid] - vx[best]);
                vy[mid] = vy[best] + 0.5 * (vy[mid] - vy[best]);
                vf[mid] = rosen_obj(vx[mid], vy[mid]);
                vx[worst] = vx[best] + 0.5 * (vx[worst] - vx[best]);
                vy[worst] = vy[best] + 0.5 * (vy[worst] - vy[best]);
                vf[worst] = rosen_obj(vx[worst], vy[worst]);
            }
        }
    }
    let mut b_idx = 0usize;
    for k in 1..3 {
        if vf[k] < vf[b_idx] {
            b_idx = k;
        }
    }
    println!(
        "{:.1}",
        ((vx[b_idx] + vy[b_idx] + vf[b_idx]) * 10000.0).round_ties_even()
    );
}
