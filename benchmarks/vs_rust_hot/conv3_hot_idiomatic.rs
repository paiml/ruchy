fn hot_conv3(n: i64, sig: &[i64; 16]) -> i64 {
    (0..n).fold(0i64, |acc, i| {
        let b = (i % 13) as usize;
        acc + sig[b] + sig[b + 1] * 2 + sig[b + 2] + sig[b + 3]
    })
}
fn main() {
    let s = [3i64, 7, 11, 5, 13, 2, 17, 9, 4, 19, 6, 15, 8, 12, 1, 10];
    println!("{}", hot_conv3(std::hint::black_box(10_000_000), std::hint::black_box(&s)));
}
