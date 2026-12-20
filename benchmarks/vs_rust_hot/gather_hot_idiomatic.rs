fn hot_gather(n: i64, table: &[i64; 16]) -> i64 {
    (0..n).fold(0i64, |acc, i| acc + table[((i * 7 + 3) % 16) as usize])
}
fn main() {
    let t = [11i64, 23, 37, 41, 53, 67, 71, 83, 97, 101, 113, 127, 131, 137, 149, 157];
    let n = std::hint::black_box(20_000_000i64);
    println!("{}", hot_gather(n, std::hint::black_box(&t)));
}
