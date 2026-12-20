fn hot_fir5(n: i64, sig: &[i64]) -> i64 {
    let mut acc = 0i64;
    for i in 0..n {
        let b = ((i % 24) + 2) as usize;
        acc += sig[b - 2] + 2 * sig[b - 1] + 4 * sig[b] + 2 * sig[b + 1] + sig[b + 2];
    }
    acc
}
fn main() {
    let s = vec![1i64,2,3,5,7,11,13,17,19,23,29,31,37,41,43,47,53,59,61,67,71,73,79,83,89,97,101,103,107,109,113,127];
    println!("{}", hot_fir5(std::hint::black_box(10_000_000), std::hint::black_box(&s)));
}
