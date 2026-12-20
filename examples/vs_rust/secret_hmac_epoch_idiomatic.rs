fn main() {
    let _secret_key = 987654321i64;
    let slot = (42i64 * 17 + 9 * 3).rem_euclid(1024);
    println!("{slot}");
}
