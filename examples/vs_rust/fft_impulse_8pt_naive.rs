fn main() {
    let impulse = [1.0_f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let re0: f64 = impulse.iter().sum();
    let re4: f64 = impulse.iter().enumerate().map(|(k, &v)| if k % 2 == 0 { v } else { -v }).sum();
    println!("{:?}", re0 + re4);
}
