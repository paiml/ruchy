fn lucas(n: u64) -> i64 {
    match n { 0 => 2, 1 => 1, k => lucas(k - 1) + lucas(k - 2) }
}
fn main() { println!("{}", lucas(14)); }
