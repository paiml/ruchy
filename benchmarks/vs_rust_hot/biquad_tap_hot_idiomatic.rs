fn hot_biquad_tap(n: i64, buf: &[i64; 32]) -> i64 {
    (0..n).fold(0i64, |acc, i| {
        let b = (i % 27) as usize;
        acc + buf[b] + buf[b + 1] * 4 + buf[b + 2] * 6 + buf[b + 3] * 4 + buf[b + 4]
    })
}
fn main() {
    let v = [5i64, 12, 9, 17, 3, 21, 8, 14, 6, 19, 11, 2, 15, 7, 23, 4, 18, 10, 16, 1, 22, 13, 20, 25, 24, 27, 26, 28, 30, 29, 31, 32];
    println!("{}", hot_biquad_tap(std::hint::black_box(10_000_000), std::hint::black_box(&v)));
}
