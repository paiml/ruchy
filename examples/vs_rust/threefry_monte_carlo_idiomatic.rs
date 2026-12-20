fn split(s: u64) -> f64 {
    let z = s.wrapping_add(0x9e3779b97f4a7c15);
    ((z ^ (z >> 30)) >> 11) as f64 * (1.0 / 9007199254740992.0)
}
fn main() {
    let r = [1u64, 2, 5, 6].map(split);
    println!("{:?}", r[0]*r[0] + r[1]*r[1] + r[2]*r[2] + r[3]*r[3]);
}
