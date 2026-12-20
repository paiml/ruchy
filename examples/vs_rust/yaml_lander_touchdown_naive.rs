fn touchdown_step(alt: f64, vel: f64, fuel: f64, thr: f64) -> f64 {
    let burn = if fuel > 0.0 { fuel.min(thr.clamp(0.0, 1.0)) } else { 0.0 };
    let nvel = vel + (burn * 3.2 - 1.62) * 0.1;
    let nalt = (alt + nvel * 0.1).max(0.0);
    nalt + nvel.abs()
}
fn main() {
    println!("{:?}", touchdown_step(40.0, -1.5, 12.0, 0.75) + touchdown_step(0.02, -0.5, 5.0, 1.0));
}
