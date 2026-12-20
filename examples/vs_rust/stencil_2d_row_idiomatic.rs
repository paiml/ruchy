fn main() {
    let g = [1.0f64, 2.0, 4.0, 8.0, 16.0, 8.0, 4.0, 2.0];
    let acc: f64 = g.windows(3).map(|w| 0.25 * w[0] + 0.5 * w[1] + 0.25 * w[2]).sum();
    println!("{acc:?}");
}
