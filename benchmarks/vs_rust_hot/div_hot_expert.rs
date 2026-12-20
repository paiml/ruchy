fn hot_div(n: i64, d: i64) -> i64 {
    let mut acc = 0i64;
    let denom = (d + 1).max(1);
    for i in 0..n {
        acc = acc.wrapping_add((i * 13 + 5) / denom + (i % 7));
    }
    acc
}
fn main() {
    println!("{}", hot_div(std::hint::black_box(20_000_000), std::hint::black_box(6)));
}
