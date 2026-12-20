fn hot_lut_mix(n: i64, lut: &[i64; 32]) -> i64 {
    let mut acc = 7i64;
    for i in 0..n {
        let k1 = ((i * 7 + 3) & 31) as usize;
        let k2 = ((i * 13 + 5) & 31) as usize;
        acc += unsafe { *lut.get_unchecked(k1) } * 3 - unsafe { *lut.get_unchecked(k2) };
    }
    acc
}
fn main() {
    let t = [11i64, 23, 5, 19, 31, 2, 17, 29, 7, 13, 3, 27, 9, 21, 15, 25, 12, 24, 6, 20, 32, 4, 18, 30, 8, 14, 1, 28, 10, 22, 16, 26];
    println!("{}", hot_lut_mix(std::hint::black_box(20_000_000), std::hint::black_box(&t)));
}
