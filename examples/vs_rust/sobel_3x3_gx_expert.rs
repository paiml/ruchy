fn main() {
    let p = [10i64, 20, 40, 15, 25, 55, 12, 22, 48];
    let gx = unsafe { (*p.get_unchecked(2) - *p.get_unchecked(0)) + 2 * (*p.get_unchecked(5) - *p.get_unchecked(3)) + (*p.get_unchecked(8) - *p.get_unchecked(6)) };
    println!("{gx}");
}
