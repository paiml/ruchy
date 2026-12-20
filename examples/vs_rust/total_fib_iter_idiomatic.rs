fn pell(n: usize) -> i64 {
    (0..n).fold((0i64, 1i64), |(a, b), _| (b, 2 * b + a)).0
}
fn main() { println!("{}", pell(10)); }
