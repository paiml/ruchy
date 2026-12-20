#[inline(always)]
fn wavg(x: i64, y: i64, wx: i64, wy: i64) -> i64 { (x * wx + y * wy) / (wx + wy) }
fn main() { println!("{}", wavg(80, 100, 3, 7) + wavg(50, 90, 2, 6)); }
