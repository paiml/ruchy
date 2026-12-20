fn window_mean(total: i64, stride: i64) -> Option<i64> { (total + stride.checked_div(2)?).checked_div(stride) }
fn main() {
    let ans = window_mean(1045, 8).unwrap_or(0) + window_mean(2310, 12).unwrap_or(0) + window_mean(775, 5).unwrap_or(0);
    println!("{ans}");
}
