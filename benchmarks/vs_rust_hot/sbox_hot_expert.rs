fn hot_sbox(n: i64, sbox: &[i64; 16]) -> i64 {
    let mut state = 5i64;
    for i in 0..n { state += unsafe { *sbox.get_unchecked(((i * 5 + 1) & 15) as usize) } * 3; }
    state
}
fn main() {
    let s = [14i64, 4, 13, 1, 2, 15, 11, 8, 3, 10, 6, 12, 5, 9, 0, 7];
    println!("{}", hot_sbox(std::hint::black_box(20_000_000), std::hint::black_box(&s)));
}
