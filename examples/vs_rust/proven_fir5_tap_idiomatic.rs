fn fir5(s: &[i64; 5]) -> i64 {
    [1, 4, 6, 4, 1].iter().zip(s.iter()).map(|(w, x)| w * x).sum()
}
fn main() { println!("{}", fir5(&[10, 20, 30, 20, 10])); }
