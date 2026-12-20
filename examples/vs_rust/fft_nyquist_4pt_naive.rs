fn main() {
    let sig = [1.0_f64, -1.0, 1.0, -1.0];
    let nyq: f64 = sig.iter().enumerate().map(|(k, &v)| if k % 2 == 0 { v } else { -v }).sum();
    println!("{:?}", nyq.abs());
}
