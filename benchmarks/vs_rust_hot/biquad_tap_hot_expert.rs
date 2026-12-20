fn hot_biquad_tap(n: i64, buf: &[i64; 32]) -> i64 {
    let mut acc = 0i64;
    for i in 0..n {
        let b = (i % 27) as usize;
        acc += unsafe {
            *buf.get_unchecked(b)
                + *buf.get_unchecked(b + 1) * 4
                + *buf.get_unchecked(b + 2) * 6
                + *buf.get_unchecked(b + 3) * 4
                + *buf.get_unchecked(b + 4)
        };
    }
    acc
}
fn main() {
    let v = [5i64, 12, 9, 17, 3, 21, 8, 14, 6, 19, 11, 2, 15, 7, 23, 4, 18, 10, 16, 1, 22, 13, 20, 25, 24, 27, 26, 28, 30, 29, 31, 32];
    println!("{}", hot_biquad_tap(std::hint::black_box(10_000_000), std::hint::black_box(&v)));
}
