fn main() {
    let l00 = 4.0_f64.sqrt();
    let l10 = 2.0 / l00;
    let l11 = (5.0 - l10 * l10).sqrt();
    let l21 = 1.0 / l11;
    let l22 = (3.0 - l21 * l21).sqrt();
    println!("{:?}", l00 + l11 + l22);
}
