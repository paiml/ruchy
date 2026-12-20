fn hot_div(n: i64, d: i64) -> i64 {
    let denom = d + 1;
    (0..n).fold(0i64, |acc, i| acc + (i * 13 + 5).checked_div(denom).unwrap_or(0) + (i % 7))
}
fn main() {
    println!("{}", hot_div(std::hint::black_box(20_000_000), std::hint::black_box(6)));
}
