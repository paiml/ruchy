fn tri(n: u64) -> u64 {
    (1..=n).sum()
}
fn main() {
    println!("{}", tri(100));
}
