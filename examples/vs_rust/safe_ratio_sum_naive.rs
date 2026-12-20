fn main() {
    let mut s = 0i64;
    for i in 1..101i64 {
        s += (i * 17) / (i + 3);
    }
    println!("{s}");
}
