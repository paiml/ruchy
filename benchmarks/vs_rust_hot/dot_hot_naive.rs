fn hot_dot(n: i64, a: &[i64], b: &[i64]) -> i64 {
    let mut acc = 0i64;
    for i in 0..n {
        let k = ((i * 3 + 1) % 16) as usize;
        acc += a[k] * b[k];
    }
    acc
}
fn main() {
    let a = vec![2i64, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53];
    let b = vec![5i64, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61];
    println!("{}", hot_dot(std::hint::black_box(20_000_000), std::hint::black_box(&a), std::hint::black_box(&b)));
}
