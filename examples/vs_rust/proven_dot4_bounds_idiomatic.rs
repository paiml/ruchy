fn dot4(a: &[i64; 4], b: &[i64; 4]) -> i64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}
fn main() { println!("{}", dot4(&[3, 5, 7, 11], &[2, 4, 6, 8])); }
