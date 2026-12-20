fn main() {
    let box16 = vec![14i64, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7];
    let mut state = 5i64;
    for step in 0..24 { state += box16[(step * 3 + 1) % 16]; }
    println!("{state}");
}
