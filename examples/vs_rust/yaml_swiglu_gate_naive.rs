fn main() {
    let g = 1.5f64;
    let res = 2.0 * (g / (1.0 + (-g).exp()));
    println!("{res:?}");
}
