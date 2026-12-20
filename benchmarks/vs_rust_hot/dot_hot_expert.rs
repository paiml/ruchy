fn hot_dot(n: i64, a: &[i64; 16], b: &[i64; 16]) -> i64 {
    let mut acc = 0i64;
    for i in 0..n {
        let k = ((i * 3 + 1) & 15) as usize;
        acc += unsafe { *a.get_unchecked(k) * *b.get_unchecked(k) };
    }
    acc
}
fn main() {
    let a = [2i64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53];
    let b = [5i64, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61];
    println!("{}", hot_dot(std::hint::black_box(20_000_000), std::hint::black_box(&a), std::hint::black_box(&b)));
}
