fn main() {
    let a = [4.0f64, 2.0, 2.0, 5.0];
    let l00 = a[0].sqrt();
    let l10 = a[2] / l00;
    let l11 = (a[3] - l10 * l10).sqrt();
    println!("{:?}", l00 + l11);
}
