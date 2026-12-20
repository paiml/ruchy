fn main() {
    let (mut a, mut b) = (2i64, 1i64);
    for _ in 0..14 { let c = a + b; a = b; b = c; }
    println!("{a}");
}
