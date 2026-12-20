fn main() {
    let (mut a, mut b) = (0i64, 1i64);
    for _ in 0..11 { let next = (b << 1).wrapping_add(a); a = b; b = next; }
    println!("{a}");
}
