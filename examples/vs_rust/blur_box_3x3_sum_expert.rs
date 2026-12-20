fn main() {
    let t = [8i64, 12, 16, 14, 24, 18, 10, 20, 14];
    let ans = unsafe { (*t.get_unchecked(0) + *t.get_unchecked(2) + *t.get_unchecked(6) + *t.get_unchecked(8)) + 2 * (*t.get_unchecked(1) + *t.get_unchecked(3) + *t.get_unchecked(5) + *t.get_unchecked(7)) + 4 * *t.get_unchecked(4) };
    println!("{ans}");
}
