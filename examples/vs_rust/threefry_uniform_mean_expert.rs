fn main() {
    let mut s = 0.0_f64;
    for k in [7u64, 11, 13, 17] { s += ((k.wrapping_mul(0x5851F42D4C957F2D) >> 11) as f64) * 1.1102230246251565e-16; }
    println!("{:?}", s * 0.25);
}
