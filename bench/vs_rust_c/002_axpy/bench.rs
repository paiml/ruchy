fn axpy_update(alpha: f64, src: &[f64], dst: &mut [f64]) -> f64 {
    for (y, &x) in dst.iter_mut().zip(src.iter()) {
        *y += alpha * x;
    }
    dst.iter().sum()
}

fn main() {
    let n = 1536usize;
    let xvec: Vec<f64> = (0..n).map(|k| ((k % 9) + 1) as f64 * 0.25).collect();
    let mut yvec: Vec<f64> = (0..n).map(|k| ((k * 7) % 15) as f64 * 0.125).collect();
    let res = (axpy_update(2.5, &xvec, &mut yvec) * 16.0).round();
    println!("{res:.1}");
}
