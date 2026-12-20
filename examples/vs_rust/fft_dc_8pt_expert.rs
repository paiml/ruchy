fn main() {
    let wave = [2.0f64, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0];
    let mut dc = 0.0;
    for i in 0..8 { unsafe { dc += *wave.get_unchecked(i); } }
    println!("{dc:.6}");
}
