#[inline(always)]
fn u01(k: u64) -> f64 { ((k.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64) * 1.1102230246251565e-16 }
fn main() {
    let v = u01(1).mul_add(u01(1), u01(2)*u01(2)) + u01(5).mul_add(u01(5), u01(6)*u01(6));
    println!("{v:?}");
}
