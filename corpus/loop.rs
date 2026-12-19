fn main() {
    let mut acc: i64 = 0;
    for i in 0..5_000_000i64 {
        acc = acc + i * 3 - i / 7 + i % 5;
    }
    println!("{acc}");
}
