#[repr(transparent)]
struct SecretI64(i64);
#[inline(always)]
fn tag_public(_s: SecretI64, pub_id: i64) -> i64 {
    pub_id * 7 + 1
}
fn main() {
    println!("{}", tag_public(SecretI64(99991), 6));
}
