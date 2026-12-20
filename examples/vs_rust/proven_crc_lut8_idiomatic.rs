fn main() {
    let lut = [7i64, 13, 19, 29, 31, 37, 43, 53];
    let h = (0..12).fold(17i64, |acc, i| acc + lut[(i * 5 + 3) % 8] * 3);
    println!("{h}");
}
