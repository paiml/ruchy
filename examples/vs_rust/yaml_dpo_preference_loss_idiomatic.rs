fn dpo_term(pi: (f64, f64), rf: (f64, f64), beta: f64) -> f64 {
    let z = -beta * ((pi.0 - rf.0) - (pi.1 - rf.1));
    z.max(0.0) + (-z.abs()).exp().ln_1p()
}
fn main() { println!("{:?}", dpo_term((-1.2, -2.4), (-1.5, -2.0), 0.1) + dpo_term((-0.8, -1.9), (-1.1, -1.7), 0.2)); }
