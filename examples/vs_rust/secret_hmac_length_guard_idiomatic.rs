fn public_tag(pub_len: usize) -> usize { pub_len.saturating_mul(3) + 7 }
fn main() { println!("{}", public_tag(32)); }
