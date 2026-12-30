fn main() {
    const NODES: usize = 10;
    let mut xs = [0.0f64; NODES];
    let mut ys = [0.0f64; NODES];
    for i in 0..NODES {
        let t = i as f64 / (NODES - 1) as f64;
        let x = -1.0 + 2.0 * t;
        xs[i] = x;
        ys[i] = 1.0 / (1.0 + 4.0 * x * x) + 0.2 * x;
    }
    let mut eval_total = 0.0f64;
    for q in 0..64usize {
        let xq = -0.95 + 1.9 * q as f64 / 63.0;
        let mut interp = 0.0f64;
        for i in 0..NODES {
            let mut basis = 1.0f64;
            for j in 0..NODES {
                if i != j {
                    let denom = xs[i] - xs[j];
                    if denom.abs() > 1e-12 {
                        basis *= (xq - xs[j]) / denom;
                    }
                }
            }
            interp += ys[i] * basis;
        }
        eval_total += interp;
    }
    println!("{:.1}", (eval_total * 10000.0).round_ties_even());
}
