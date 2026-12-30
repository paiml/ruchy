fn main() {
    let b0 = 0.0674552738890719f64;
    let b1 = 0.1349105477781438f64;
    let b2 = 0.0674552738890719f64;
    let a1 = -1.1429805025399011f64;
    let a2 = 0.4128015980961888f64;
    let mut z1 = 0.0f64;
    let mut z2 = 0.0f64;
    let mut out_energy = 0.0f64;
    for n in 0..512usize {
        let xn = (n as f64 * 0.18).sin() + 0.4 * (n as f64 * 1.15).sin();
        let yn = b0 * xn + z1;
        z1 = b1 * xn - a1 * yn + z2;
        z2 = b2 * xn - a2 * yn;
        out_energy += yn * yn;
    }
    println!("{:.1}", (out_energy * 1000.0).round_ties_even());
}
