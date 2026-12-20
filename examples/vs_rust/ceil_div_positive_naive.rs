fn ceil_div(n: i64, d: i64) -> i64 { (n + d - 1) / d }
fn main() { println!("{}", ceil_div(100, 7) + ceil_div(64, 8) + ceil_div(13, 5)); }
