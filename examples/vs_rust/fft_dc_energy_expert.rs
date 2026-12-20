fn main() {
    let sig = [1.0_f64, 2.0, 3.0, 4.0];
    let dc = (sig[0] + sig[1]) + (sig[2] + sig[3]);
    println!("{:?}", dc * dc);
}
