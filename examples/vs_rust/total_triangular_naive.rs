fn tri(n: u64) -> u64 {
    if n == 0 { 0 } else { n + tri(n - 1) }
}
fn main() {
    println!("{}", tri(100));
}
