fn main() {
    let a = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0];
    let b = [2.0f32, 1.0, 0.5, 3.0, 1.5, 2.5];
    let mut out = [0.0f32; 4];
    for i in 0..2 {
        for k in 0..2 {
            let mut s = 0.0f32;
            for j in 0..3 {
                s += a[i * 3 + j] * b[j * 2 + k];
            }
            out[k * 2 + i] = s;
        }
    }
    let total: f32 = out.iter().sum();
    println!("{:.1}", (total as f64 * 100.0).round());
}
