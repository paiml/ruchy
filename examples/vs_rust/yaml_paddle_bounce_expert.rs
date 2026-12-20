fn main() {
    let nx = 400.0f64 + 120.0 * 0.016;
    println!("{:?}", nx.abs().clamp(0.0, 800.0));
}
