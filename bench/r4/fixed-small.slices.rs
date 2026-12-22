/// The lower factor of a symmetric matrix, by rows.
fn factor(a: &[f64], d: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0f64; d * d];
    for i in 0..d {
        let (done, rest) = l.split_at_mut(i * d);
        let row = &mut rest[..d];
        for j in 0..i {
            let other = &done[j * d..][..d];
            let mut s = a[i * d + j];
            for (p, q) in row[..j].iter().zip(&other[..j]) {
                s -= p * q;
            }
            row[j] = s / other[j];
        }
        let mut s = a[i * d + i];
        for p in &row[..i] {
            s -= p * p;
        }
        if s.is_nan() || s <= 0.0 {
            return None;
        }
        row[i] = s.sqrt();
    }
    Some(l)
}

/// Solves `l lᵀ w = b`.
fn solve(l: &[f64], b: &[f64], d: usize) -> Vec<f64> {
    let mut w = b.to_vec();
    for i in 0..d {
        let row = &l[i * d..][..d];
        let mut s = w[i];
        for (p, q) in row[..i].iter().zip(&w[..i]) {
            s -= p * q;
        }
        w[i] = s / row[i];
    }
    for i in (0..d).rev() {
        let mut s = w[i];
        for k in i + 1..d {
            s -= l[k * d + i] * w[k];
        }
        w[i] = s / l[i * d + i];
    }
    w
}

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
    let l = factor(&a, d);
    let w = l.map_or_else(|| vec![0.0; d], |l| solve(&l, &b, d));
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
    let (rows, d) = (512usize, 8usize);
    let mut s = 1u64;
    let mut next = || {
        s = (s * 1103515245 + 12345) % 2147483648;
        (s / 65536) as f64 / 32768.0
    };
    let x: Vec<f64> = (0..rows * d).map(|_| next()).collect();
    let y: Vec<f64> = x.chunks_exact(d).map(|row| next() + row[0]).collect();
    let mut acc = 0.0f64;
    for round in 0..40000 {
        acc += fit(&x, &y, d, (round + 1) as f64);
    }
    println!("{acc:?}");
}
