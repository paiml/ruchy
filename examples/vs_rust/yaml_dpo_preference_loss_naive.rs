fn softplus(x: f64) -> f64 { (1.0 + x.exp()).ln() }
fn dpo(pw: f64, pl: f64, rw: f64, rl: f64, beta: f64) -> f64 {
    softplus(-beta * ((pw - rw) - (pl - rl)))
}
fn main() { println!("{:?}", dpo(-1.2, -2.4, -1.5, -2.0, 0.1) + dpo(-0.8, -1.9, -1.1, -1.7, 0.2)); }
