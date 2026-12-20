fn jacobsthal(n: u64) -> i64 {
    match n { 0 => 0, 1 => 1, k => jacobsthal(k - 1) + 2 * jacobsthal(k - 2) }
}
fn main() { println!("{}", jacobsthal(12)); }
