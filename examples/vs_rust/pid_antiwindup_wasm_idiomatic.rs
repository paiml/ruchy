struct Gains { kp: f64, ki: f64, kd: f64 }
fn run_pid(g: Gains, e: f64, prev: f64, i: f64, dt: f64) -> f64 {
    let ni = (i + e * dt).clamp(-50.0, 50.0);
    (g.kp * e + g.ki * ni + g.kd * ((e - prev) / dt)).clamp(-100.0, 100.0)
}
fn main() {
    let g = Gains { kp: 2.0, ki: 0.5, kd: 0.1 };
    println!("{:?}", run_pid(g, 12.0, 10.0, 4.0, 0.02) + run_pid(Gains { kp: 2.0, ki: 0.5, kd: 0.1 }, -3.5, 1.0, 2.0, 0.02));
}
