fn main() {
    let lut = [7i64, 13, 19, 29, 31, 37, 43, 53];
    let mut h = 17i64;
    for i in 0..12 { h += unsafe { *lut.get_unchecked((i * 5 + 3) & 7) } * 3; }
    println!("{h}");
}
