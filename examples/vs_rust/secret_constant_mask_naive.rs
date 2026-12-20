fn tag_public(_s: i64, pub_id: i64) -> i64 {
    pub_id * 7 + 1
}
fn main() {
    let key = 99991i64;
    println!("{}", tag_public(key, 6));
}
