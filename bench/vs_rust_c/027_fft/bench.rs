use std::f64::consts::PI;

fn main() {
    let re_in = [1.0f64, 2.0, 3.0, 4.0, 2.0, 1.0, 0.0, -1.0];
    let im_in = [0.0f64, 0.5, -0.5, 1.0, 0.0, -1.0, 0.5, 0.0];
    let n = re_in.len();
    let mut mag_sum = 0.0f64;
    for k in 0..n {
        let mut r = 0.0f64;
        let mut im = 0.0f64;
        for j in 0..n {
            let ang = -2.0 * PI * (k * j) as f64 / n as f64;
            let (s, c) = ang.sin_cos();
            r += re_in[j] * c - im_in[j] * s;
            im += re_in[j] * s + im_in[j] * c;
        }
        mag_sum += (r * r + im * im).sqrt();
    }
    println!("{:.1}", (mag_sum * 100.0).round());
}
