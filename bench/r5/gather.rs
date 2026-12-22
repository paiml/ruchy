fn gather(d: &[f64], ix: &[usize]) -> f64 {
    let mut s = 0.0f64;
    for &i in ix {
        s += d[i];
    }
    s
}

fn main() {
    let d: Vec<f64> = (0..1000).map(|i| i as f64 * 0.5).collect();
    let mut ix = vec![0usize; 1000];
    let mut j = 1;
    for i in &mut ix {
        *i = j;
        j = (j * 21 + 1) % 1000;
    }
    let mut acc = 0.0f64;
    for _ in 0..1000 {
        acc += gather(&d, &ix);
    }
    println!("{acc:?}");
}
