use std::f64::consts::PI;

fn main() {
    let wave = [1.0f64, 3.0, 2.0, 0.0, -1.0, -2.0, 1.0, 4.0];
    let n = wave.len();
    let mut power = 0.0f64;
    for k in 0..=(n / 2) {
        let mut r = 0.0f64;
        let mut im = 0.0f64;
        for j in 0..n {
            let ang = -2.0 * PI * (k * j) as f64 / n as f64;
            r += wave[j] * ang.cos();
            im += wave[j] * ang.sin();
        }
        power += r * r + im * im;
    }
    println!("{:.1}", (power * 100.0).round());
}
