fn pell(n: u64, a: i64, b: i64) -> i64 { if n == 0 { a } else { pell(n - 1, b, 2 * b + a) } }
fn main() { println!("{}", pell(11, 0, 1)); }
