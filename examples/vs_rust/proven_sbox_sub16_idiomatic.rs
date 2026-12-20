fn main() {
    let box16 = [14i64, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7];
    let state = (0..24).fold(5i64, |acc, step| acc + box16[(step * 3 + 1) % 16]);
    println!("{state}");
}
