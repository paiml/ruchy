fn hot_sbox(n: i64, sbox: &[i64; 16]) -> i64 {
    (0..n).fold(5i64, |acc, i| acc + sbox[((i * 5 + 1) % 16) as usize] * 3)
}
fn main() {
    let s = [14i64, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7];
    println!("{}", hot_sbox(std::hint::black_box(20_000_000), std::hint::black_box(&s)));
}
