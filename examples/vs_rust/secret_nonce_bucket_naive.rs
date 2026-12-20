fn bucket_of(epoch: i64) -> i64 { (epoch * 13 + 5) % 64 }
fn main() { println!("{}", bucket_of(19) + bucket_of(47)); }
