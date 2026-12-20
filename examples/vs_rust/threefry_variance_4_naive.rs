fn u01(k: u64) -> f64 { ((k.wrapping_mul(0x9e3779b97f4a7c15) >> 11) as f64) * 1.1102230246251565e-16 }
fn main() {
    let a = [u01(19), u01(23), u01(29), u01(31)];
    let m = (a[0] + a[1] + a[2] + a[3]) * 0.25;
    let v = ((a[0]-m).powi(2) + (a[1]-m).powi(2) + (a[2]-m).powi(2) + (a[3]-m).powi(2)) * 0.25;
    println!("{v:?}");
}
