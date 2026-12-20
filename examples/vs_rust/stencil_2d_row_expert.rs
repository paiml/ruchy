fn main() {
    let g = [1.0f64, 2.0, 4.0, 8.0, 16.0, 8.0, 4.0, 2.0];
    let mut acc = 0.0f64;
    for i in 1..7 {
        unsafe {
            acc += 0.25 * *g.get_unchecked(i - 1) + 0.5 * *g.get_unchecked(i) + 0.25 * *g.get_unchecked(i + 1);
        }
    }
    println!("{acc:?}");
}
