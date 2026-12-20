struct SecretI64(i64);
fn tag_public(_s: SecretI64, pub_id: i64) -> i64 {
    pub_id * 7 + 1
}
fn main() {
    let key = SecretI64(99991);
    println!("{}", tag_public(key, 6));
}
