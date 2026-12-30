fn duffing_accel(pos: f64, vel: f64) -> f64 {
    -0.15 * vel - 2.0 * pos - 0.3 * pos * pos * pos
}

fn main() {
    let steps = 400usize;
    let dt = 0.025f64;
    let mut y = 1.25f64;
    let mut v = 0.0f64;
    let mut energy_trace = 0.0f64;
    for _ in 0..steps {
        let k1y = v;
        let k1v = duffing_accel(y, v);
        let k2y = v + 0.5 * dt * k1v;
        let k2v = duffing_accel(y + 0.5 * dt * k1y, k2y);
        let k3y = v + 0.5 * dt * k2v;
        let k3v = duffing_accel(y + 0.5 * dt * k2y, k3y);
        let k4y = v + dt * k3v;
        let k4v = duffing_accel(y + dt * k3y, k4y);
        y += (dt / 6.0) * (k1y + 2.0 * k2y + 2.0 * k3y + k4y);
        v += (dt / 6.0) * (k1v + 2.0 * k2v + 2.0 * k3v + k4v);
        energy_trace += 0.5 * v * v + y * y;
    }
    println!("{:.1}", (energy_trace * 1000.0).round_ties_even());
}
