fn bucket_of(epoch: u64) -> u64 { (epoch.wrapping_mul(13).wrapping_add(5)) & 63 }
fn main() { println!("{}", bucket_of(19) + bucket_of(47)); }
