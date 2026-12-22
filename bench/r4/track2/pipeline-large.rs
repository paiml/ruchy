use trueno_solve::cholesky_f64;

fn fit(x: &[f64], y: &[f64], d: usize, ridge: f64) -> f64 {
    let mut a = vec![0.0f64; d * d];
    let mut b = vec![0.0f64; d];
    for (row, &t) in x.chunks_exact(d).zip(y) {
        for (i, ((&v, sums), s)) in row
            .iter()
            .zip(a.chunks_exact_mut(d))
            .zip(&mut b)
            .enumerate()
        {
            *s += v * t;
            for (sum, &u) in sums[..=i].iter_mut().zip(row) {
                *sum += v * u;
            }
        }
    }
    for i in 0..d {
        a[i * d + i] += ridge;
    }
    let Ok(l) = cholesky_f64(&a, d) else {
        return 0.0;
    };
    let Ok(w) = l.solve(&b) else { return 0.0 };
    let mut loss = 0.0f64;
    for (row, &t) in x.chunks_exact(d).zip(y) {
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
    let mut acc = 0.0f64;
    for round in 0..80 {
        acc += fit(&x, &y, d, (round + 1) as f64);
    }
    println!("{acc:?}");
}
