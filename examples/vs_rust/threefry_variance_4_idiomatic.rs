fn main() {
    let xs = [19u64, 23, 29, 31].map(|k| ((k.wrapping_mul(6364136223846793005) >> 11) as f64) / 9007199254740992.0);
    let m = xs.iter().sum::<f64>() * 0.25;
    let v = xs.iter().map(|x| (x - m) * (x - m)).sum::<f64>() * 0.25;
    println!("{v:?}");
}
