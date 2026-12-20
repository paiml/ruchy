fn lucas(n: usize) -> i64 {
    (0..n).fold((2i64, 1i64), |(a, b), _| (b, a + b)).0
}
fn main() { println!("{}", lucas(14)); }
