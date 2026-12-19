fn main() {
    let mut x = 0.0f64;
    let mut i: i64 = 0;
    while i < 5_000_000 {
        x = x * 0.999 + 1.5;
        i += 1;
    }
    println!("{x:?}");
}
