fn pell(n: u64) -> i64 {
    match n { 0 => 0, 1 => 1, k => 2 * pell(k - 1) + pell(k - 2) }
}
fn main() { println!("{}", pell(10)); }
