fn main() {
    let (a, _) = (0..11).fold((0i64, 1i64), |(a, b), _| (b, 2 * b + a));
    println!("{a}");
}
