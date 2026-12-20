fn main() {
    let (mut a, mut b) = (0i64, 1i64);
    for _ in 0..12 { let c = b + (a << 1); a = b; b = c; }
    println!("{a}");
}
