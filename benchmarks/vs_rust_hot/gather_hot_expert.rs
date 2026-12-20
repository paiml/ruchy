fn hot_gather(n: i64, table: &[i64; 16]) -> i64 {
    let mut acc: i64 = 0;
    let mut i: i64 = 0;
    while i < n {
        let idx = ((i * 7 + 3) & 15) as usize;
        acc += unsafe { *table.get_unchecked(idx) };
        i += 1;
    }
    acc
}
fn main() {
    let t = [11i64, 23, 37, 41, 53, 67, 71, 83, 97, 101, 113, 127, 131, 137, 149, 157];
    let n = std::hint::black_box(20_000_000i64);
    println!("{}", hot_gather(n, std::hint::black_box(&t)));
}
