fn main() {
    let lut = vec![7i64, 13, 19, 29, 31, 37, 43, 53];
    let mut h = 17i64;
    for i in 0..12 { h += lut[(i * 5 + 3) % 8] * 3; }
    println!("{h}");
}
