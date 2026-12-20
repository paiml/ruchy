fn wavg(x: i64, y: i64, wx: i64, wy: i64) -> Option<i64> { (x * wx + y * wy).checked_div(wx + wy) }
fn main() { println!("{}", wavg(80, 100, 3, 7).unwrap() + wavg(50, 90, 2, 6).unwrap()); }
