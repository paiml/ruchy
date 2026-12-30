fn main() {
    const DEG: usize = 16;
    let mut coef = [0.0f64; DEG];
    for (k, slot) in coef.iter_mut().enumerate() {
        let sign = if (k % 2) == 0 { 1.0 } else { -1.0 };
        let denom = ((k + 1) * (k + 2)) as f64;
        *slot = sign * (1.25 / denom);
    }
    let mut eval_acc = 0.0f64;
    for q in 0..128usize {
        let x = -0.96 + 1.92 * q as f64 / 127.0;
        let two_x = 2.0 * x;
        let mut b1 = 0.0f64;
        let mut b2 = 0.0f64;
        let mut d1 = 0.0f64;
        let mut d2 = 0.0f64;
        for rev in 1..DEG {
            let idx = DEG - rev;
            let b0 = coef[idx] + two_x * b1 - b2;
            let d0 = 2.0 * b1 + two_x * d1 - d2;
            b2 = b1;
            b1 = b0;
            d2 = d1;
            d1 = d0;
        }
        let val = coef[0] + x * b1 - b2;
        let deriv = b1 + x * d1 - d2;
        eval_acc += val * val + 0.1 * deriv.abs();
    }
    println!("{:.1}", (eval_acc * 10000.0).round_ties_even());
}
