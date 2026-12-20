fn main() {
    let t = [8i64, 12, 16, 14, 24, 18, 10, 20, 14];
    let w = [1i64, 2, 1, 2, 4, 2, 1, 2, 1];
    let ans: i64 = t.iter().zip(w.iter()).map(|(a, b)| a * b).sum();
    println!("{ans}");
}
