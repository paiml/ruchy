fn main() {
    let nyq: f64 = [1.0_f64, -1.0, 1.0, -1.0].iter().map(|v| v.abs()).sum();
    println!("{nyq:?}");
}
