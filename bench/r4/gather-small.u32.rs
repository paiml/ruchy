fn gather(d: &[f64], ix: &[u32], start: f64) -> f64 {
    let mut s = start;
    for &i in ix {
        s += d[i as usize];
    }
    s
}

fn main() {
    let n = 32768;
    let mut d = vec![0.0f64; n];
    let mut ix = vec![0u32; n];
    let mut x = 1.0f64;
    let mut j = 1u64;
    for i in 0..n {
        d[i] = x;
        x = x * 0.5 + 0.375;
        ix[i] = j as u32;
        j = (j * 5 + 1) % n as u64;
    }
    let mut acc = 0.0f64;
    for _ in 0..20000 {
        acc = gather(&d, &ix, acc);
    }
    println!("{acc:?}");
}
