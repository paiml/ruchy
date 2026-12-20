fn partition_id(tenant: i64, region: i64) -> i64 { (tenant * 31 + region * 7 + 11).rem_euclid(256) }
fn main() { println!("{}", partition_id(108, 3) + partition_id(25, 1)); }
