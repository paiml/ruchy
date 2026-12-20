fn jacobsthal(n: usize) -> i64 {
    (0..n).fold((0i64, 1i64), |(a, b), _| (b, b + 2 * a)).0
}
fn main() { println!("{}", jacobsthal(12)); }
