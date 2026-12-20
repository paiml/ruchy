fn hot_conv3(n: i64, sig: &[i64; 16]) -> i64 {
    let mut acc = 0i64;
    for i in 0..n {
        let b = (i % 13) as usize;
        acc += unsafe {
            *sig.get_unchecked(b)
                + *sig.get_unchecked(b + 1) * 2
                + *sig.get_unchecked(b + 2)
                + *sig.get_unchecked(b + 3)
        };
    }
    acc
}
fn main() {
    let s = [3i64, 7, 11, 5, 13, 2, 17, 9, 4, 19, 6, 15, 8, 12, 1, 10];
    println!("{}", hot_conv3(std::hint::black_box(10_000_000), std::hint::black_box(&s)));
}
