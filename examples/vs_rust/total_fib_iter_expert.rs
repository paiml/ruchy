fn main() {
    let (mut a, mut b) = (0i64, 1i64);
    for _ in 0..10 { let c = (b << 1) + a; a = b; b = c; }
    println!("{a}");
}
