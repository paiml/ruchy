fn main() {
    const NB: usize = 8;
    let dt = 0.05f64;
    let soft2 = 0.25f64;
    let mut bx = [0.0f64; NB];
    let mut by = [0.0f64; NB];
    let mut bvx = [0.0f64; NB];
    let mut bvy = [0.0f64; NB];
    let mut ax = [0.0f64; NB];
    let mut ay = [0.0f64; NB];
    let mut ax_new = [0.0f64; NB];
    let mut ay_new = [0.0f64; NB];
    let mut mass = [0.0f64; NB];
    for i in 0..NB {
        let f_i = i as f64;
        bx[i] = (f_i - 3.5) * 1.15;
        by[i] = ((i * 5 + 1) % 7) as f64 * 0.65 - 1.8;
        bvx[i] = -0.12 * by[i];
        bvy[i] = 0.12 * bx[i];
        mass[i] = 0.8 + 0.15 * (i % 4) as f64;
    }
    for i in 0..NB {
        let mut fx = 0.0f64;
        let mut fy = 0.0f64;
        for j in 0..NB {
            if i != j {
                let rx = bx[j] - bx[i];
                let ry = by[j] - by[i];
                let d2 = rx * rx + ry * ry + soft2;
                let inv_d3 = 1.0 / (d2 * d2.sqrt());
                fx += mass[j] * rx * inv_d3;
                fy += mass[j] * ry * inv_d3;
            }
        }
        ax[i] = fx;
        ay[i] = fy;
    }
    for _ in 0..40 {
        for i in 0..NB {
            bx[i] += bvx[i] * dt + 0.5 * ax[i] * dt * dt;
            by[i] += bvy[i] * dt + 0.5 * ay[i] * dt * dt;
        }
        for i in 0..NB {
            let mut fx = 0.0f64;
            let mut fy = 0.0f64;
            for j in 0..NB {
                if i != j {
                    let rx = bx[j] - bx[i];
                    let ry = by[j] - by[i];
                    let d2 = rx * rx + ry * ry + soft2;
                    let inv_d3 = 1.0 / (d2 * d2.sqrt());
                    fx += mass[j] * rx * inv_d3;
                    fy += mass[j] * ry * inv_d3;
                }
            }
            ax_new[i] = fx;
            ay_new[i] = fy;
        }
        for i in 0..NB {
            bvx[i] += 0.5 * (ax[i] + ax_new[i]) * dt;
            bvy[i] += 0.5 * (ay[i] + ay_new[i]) * dt;
            ax[i] = ax_new[i];
            ay[i] = ay_new[i];
        }
    }
    let mut kinetic = 0.0f64;
    for i in 0..NB {
        kinetic += 0.5 * mass[i] * (bvx[i] * bvx[i] + bvy[i] * bvy[i]);
    }
    let mut potential = 0.0f64;
    for i in 0..NB {
        for j in (i + 1)..NB {
            let rx = bx[j] - bx[i];
            let ry = by[j] - by[i];
            potential += (mass[i] * mass[j]) / (rx * rx + ry * ry + soft2).sqrt();
        }
    }
    println!("{:.1}", ((kinetic + potential) * 10000.0).round_ties_even());
}
