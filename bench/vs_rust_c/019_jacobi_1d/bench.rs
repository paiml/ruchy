fn main() {
    let nodes = 128usize;
    let mut temp = vec![0.0f64; nodes];
    let mut scratch = vec![0.0f64; nodes];
    temp[0] = 100.0;
    temp[nodes - 1] = 20.0;
    for _ in 0..40 {
        scratch[0] = 100.0;
        scratch[nodes - 1] = 20.0;
        for k in 1..(nodes - 1) {
            scratch[k] = 0.5 * (temp[k - 1] + temp[k + 1]);
        }
        temp.copy_from_slice(&scratch);
    }
    let total: f64 = temp.iter().sum();
    println!("{:.1}", (total * 100.0).round());
}
