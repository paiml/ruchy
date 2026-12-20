#[inline(always)]
fn cdiv(n: u64, d: u64) -> u64 { n.div_ceil(d) }
fn main() { println!("{}", cdiv(100, 7) + cdiv(64, 8) + cdiv(13, 5)); }
