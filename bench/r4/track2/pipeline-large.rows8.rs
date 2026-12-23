// The sums take eight rows at a time, the loss four.
use trueno_solve::cholesky_f64;

#[inline(never)]
fn normal(x: &[f64], y: &[f64], d: usize, a: &mut [f64], b: &mut [f64]) {
    let mut xs = x.chunks_exact(8 * d);
    let mut ys = y.chunks_exact(8);
    for (rows, ts) in (&mut xs).zip(&mut ys) {
        let r: [&[f64]; 8] = std::array::from_fn(|k| &rows[k * d..][..d]);
        for (i, s) in b[..d].iter_mut().enumerate() {
            let mut t = *s;
            for k in 0..8 {
                t += r[k][i] * ts[k];
            }
            *s = t;
        }
        for i in 0..d {
            let v: [f64; 8] = std::array::from_fn(|k| r[k][i]);
            let s = &mut a[i * d..][..=i];
            let r: [&[f64]; 8] = std::array::from_fn(|k| &r[k][..=i]);
            for j in 0..=i {
                let mut t = s[j];
                for k in 0..8 {
                    t += v[k] * r[k][j];
                }
                s[j] = t;
            }
        }
    }
    for (row, &t) in xs.remainder().chunks_exact(d).zip(ys.remainder()) {
        for (i, ((&v, sums), s)) in row
            .iter()
            .zip(a.chunks_exact_mut(d))
            .zip(&mut *b)
            .enumerate()
        {
            *s += v * t;
            for (sum, &u) in sums[..=i].iter_mut().zip(row) {
                *sum += v * u;
            }
        }
    }
}

#[inline(never)]
fn loss(x: &[f64], y: &[f64], d: usize, w: &[f64]) -> f64 {
    let w = &w[..d];
    let mut loss = 0.0f64;
    let mut xs = x.chunks_exact(4 * d);
    let mut ys = y.chunks_exact(4);
    for (rows, ts) in (&mut xs).zip(&mut ys) {
        let r: [&[f64]; 4] = std::array::from_fn(|k| &rows[k * d..][..d]);
        let mut p = [0.0f64; 4];
        for i in 0..d {
            for k in 0..4 {
                p[k] += r[k][i] * w[i];
            }
        }
        for k in 0..4 {
            let e = p[k] - ts[k];
            loss += e * e;
        }
    }
    for (row, &t) in xs.remainder().chunks_exact(d).zip(ys.remainder()) {
        let mut p = 0.0f64;
        for (v, w) in row.iter().zip(w) {
            p += v * w;
        }
        let e = p - t;
        loss += e * e;
    }
    loss
}

fn fit(x: &[f64], y: &[f64], d: usize, ridge: f64) -> f64 {
    let mut a = vec![0.0f64; d * d];
    let mut b = vec![0.0f64; d];
    for i in 0..d {
        a[i * d + i] = ridge;
    }
    normal(x, y, d, &mut a, &mut b);
    let Ok(l) = cholesky_f64(&a, d) else {
        return 0.0;
    };
    let Ok(w) = l.solve(&b) else { return 0.0 };
    (loss(x, y, d, &w) / y.len() as f64).sqrt()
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
