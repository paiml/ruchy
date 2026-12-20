fn harm_int(a: i64, b: i64) -> i64 { (2 * a * b) / (a + b) }
fn main() { println!("{}", harm_int(60, 120) + harm_int(30, 90) + harm_int(15, 45)); }
