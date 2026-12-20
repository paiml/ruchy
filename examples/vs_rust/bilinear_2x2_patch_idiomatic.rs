fn patch2x2(g: &[i64; 9]) -> i64 { g[0] + 2 * (g[1] + g[3]) + 4 * g[4] }
fn main() { println!("{}", patch2x2(&[1, 2, 3, 4, 5, 6, 7, 8, 9])); }
