fn window_mean(total: i64, stride: i64) -> i64 {
    let s = stride.max(1);
    total.wrapping_add(s / 2) / s
}
fn main() { println!("{}", window_mean(1045, 8) + window_mean(2310, 12) + window_mean(775, 5)); }
