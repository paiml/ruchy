fn main() {
    let lanes = [7u64, 11, 13, 17].map(|k| ((k.wrapping_mul(6364136223846793005) >> 11) as f64) * 1.1102230246251565e-16);
    println!("{:?}", lanes.iter().sum::<f64>() * 0.25);
}
