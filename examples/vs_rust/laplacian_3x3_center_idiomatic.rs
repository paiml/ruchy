fn lap3(g: &[i64; 9]) -> i64 { [1, 3, 5, 7].iter().map(|&i| g[i]).sum::<i64>() - 4 * g[4] }
fn main() { println!("{}", lap3(&[0, 5, 0, 5, 2, 5, 0, 5, 0])); }
