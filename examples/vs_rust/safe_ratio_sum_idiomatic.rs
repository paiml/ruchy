fn main() {
    let mut s = 0i64;
    for i in 1..101i64 {
        if let Some(q) = (i * 17).checked_div(i + 3) {
            s += q;
        }
    }
    println!("{s}");
}
