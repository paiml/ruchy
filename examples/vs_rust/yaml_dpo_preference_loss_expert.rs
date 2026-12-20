#[inline(always)]
fn dpo(pw: f64, pl: f64, rw: f64, rl: f64, b: f64) -> f64 {
    let z = -b * ((pw - rw) - (pl - rl));
    if z > 0.0 { z + (-z).exp().ln_1p() } else { z.exp().ln_1p() }
}
fn main() { println!("{:?}", dpo(-1.2, -2.4, -1.5, -2.0, 0.1) + dpo(-0.8, -1.9, -1.1, -1.7, 0.2)); }
