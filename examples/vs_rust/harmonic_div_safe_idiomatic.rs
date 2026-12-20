fn harm_int(a: i64, b: i64) -> Option<i64> { (2 * a * b).checked_div(a + b) }
fn main() {
    let s = harm_int(60, 120).unwrap() + harm_int(30, 90).unwrap() + harm_int(15, 45).unwrap();
    println!("{s}");
}
