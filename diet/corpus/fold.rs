fn main() {
    let xs = vec![0.0f64; 1000];
    let mut acc = 0.0f64;
    for _ in 0..1000 {
        acc = xs.iter().fold(acc, |a, x| a + x + 1.0);
    }
    println!("{acc:?}");
}
