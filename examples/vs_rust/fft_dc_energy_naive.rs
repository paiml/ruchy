fn main() {
    let sig = [1.0_f64, 2.0, 3.0, 4.0];
    let mut dc = 0.0;
    for i in 0..sig.len() { dc += sig[i]; }
    println!("{:?}", dc * dc);
}
