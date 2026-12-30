fn main() {
    let n = 1024usize;
    let xs: Vec<f32> = (0..n).map(|i| ((i % 8) + 1) as f32 * 0.25).collect();
    let mut ys: Vec<f32> = (0..n).map(|i| ((i * 3) % 12) as f32 * 0.5).collect();
    let gain = 1.5f32;
    for (y, &x) in ys.iter_mut().zip(xs.iter()) {
        *y += gain * x;
    }
    let total: f32 = ys.iter().sum();
    println!("{:.1}", (total as f64 * 16.0).round());
}
