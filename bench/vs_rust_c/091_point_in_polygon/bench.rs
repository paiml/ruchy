fn main() {
    const NV: usize = 10;
    let vx = [50.0f64, 60.0, 92.0, 66.0, 76.0, 50.0, 24.0, 34.0, 8.0, 40.0];
    let vy = [94.0f64, 62.0, 62.0, 42.0, 10.0, 30.0, 10.0, 42.0, 62.0, 62.0];
    let mut inside_cnt = 0u64;
    let mut weighted_hits = 0u64;
    for q in 0..256u64 {
        let qx = (((q * 19 + 3) % 48) * 2 + 1) as f64;
        let qy = (((q * 31 + 7) % 48) * 2 + 1) as f64;
        let mut crossings = 0u64;
        for edge in 0..NV {
            let prev = if edge == 0 { NV - 1 } else { edge - 1 };
            let y_a = vy[edge];
            let y_b = vy[prev];
            if (y_a > qy) != (y_b > qy) {
                let dy = y_b - y_a;
                if dy.abs() > 1e-12 {
                    let x_int = vx[edge] + (qy - y_a) * (vx[prev] - vx[edge]) / dy;
                    if qx < x_int {
                        crossings += 1;
                    }
                }
            }
        }
        if (crossings % 2) == 1 {
            inside_cnt += 1;
            weighted_hits += q + 1;
        }
    }
    println!("{}", inside_cnt * 100000 + weighted_hits);
}
