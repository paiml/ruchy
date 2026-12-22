use trueno_solve::cholesky_f64;

fn fit(x: &[[f64; 16]], y: &[f64], ridge: f64) -> f64 {
    let d = 16;
    let mut a = [[0.0f64; 16]; 16];
    let mut b = [0.0f64; 16];
    for (row, &t) in x.iter().zip(y) {
        for (i, ((&v, sums), s)) in row.iter().zip(&mut a).zip(&mut b).enumerate() {
            *s += v * t;
            for (sum, &u) in sums[..=i].iter_mut().zip(row) {
                *sum += v * u;
            }
        }
    }
    for i in 0..d {
        a[i][i] += ridge;
    }
    let w = cholesky_f64(a.as_flattened(), d).and_then(|l| l.solve(&b));
    let w = w.unwrap_or_else(|_| vec![0.0; d]);
    let mut loss = 0.0f64;
    for (row, &t) in x.iter().zip(y) {
        let mut p = 0.0f64;
        for (v, w) in row.iter().zip(&w) {
            p += v * w;
        }
        let e = p - t;
        loss += e * e;
    }
    (loss / y.len() as f64).sqrt()
}

fn main() {
    let (rows, d) = (65536usize, 16usize);
    let mut s = 1u64;
    let mut next = || {
        s = (s * 1103515245 + 12345) % 2147483648;
        (s / 65536) as f64 / 32768.0
    };
    let x: Vec<f64> = (0..rows * d).map(|_| next()).collect();
    let y: Vec<f64> = x.chunks_exact(d).map(|row| next() + row[0]).collect();
    let (x, _) = x.as_chunks::<16>();
    let mut acc = 0.0f64;
    for round in 0..80 {
        acc += fit(x, &y, (round + 1) as f64);
    }
    println!("{acc:?}");
}
