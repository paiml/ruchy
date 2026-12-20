#[inline(always)]
fn step(alt: f64, vel: f64, fuel: f64, thr: f64) -> f64 {
    let b = if fuel > 0.0 { fuel.min(thr.clamp(0.0, 1.0)) } else { 0.0 };
    let nv = (b * 3.2 - 1.62).mul_add(0.1, vel);
    nv.mul_add(0.1, alt).max(0.0) + nv.abs()
}
fn main() { println!("{:?}", step(40.0, -1.5, 12.0, 0.75) + step(0.02, -0.5, 5.0, 1.0)); }
