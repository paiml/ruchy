fn main() {
    let mut xs = vec![0.0f64; 1000];
    let mut acc = 0.0f64;
    for _ in 0..500 {
        for x in &mut xs {
            *x = *x * 0.5 + 1.0;
            acc += *x;
        }
    }
    println!("{acc:?}");
}
