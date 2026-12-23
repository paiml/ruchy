// Blocks of 64 rows; in each the sums by tiles of 4 x 8, with one of 4 x 4 at the
// end. The loss takes four rows.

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

/// Adds the products of columns `i` to `i + 3` with columns `j` to `j + W - 1`.
#[inline(always)]
fn tile<const W: usize>(x: &[f64], d: usize, i: usize, j: usize, a: &mut [f64]) {
    let mut s = [[0.0f64; W]; 4];
    for (k, s) in s.iter_mut().enumerate() {
        s.copy_from_slice(&a[(i + k) * d + j..][..W]);
    }
    for row in x.chunks_exact(d) {
        let v: &[f64; 4] = row[i..i + 4].try_into().unwrap();
        let u: &[f64; W] = row[j..j + W].try_into().unwrap();
        for k in 0..4 {
            for l in 0..W {
                s[k][l] += v[k] * u[l];
            }
        }
    }
    for (k, s) in s.iter().enumerate() {
        a[(i + k) * d + j..][..W].copy_from_slice(s);
    }
}

#[inline(never)]
fn normal(x: &[f64], y: &[f64], d: usize, a: &mut [f64], b: &mut [f64]) {
    for (x, y) in x.chunks(64 * d).zip(y.chunks(64)) {
        for (row, &t) in x.chunks_exact(d).zip(y) {
            for (s, &v) in b.iter_mut().zip(row) {
                *s += v * t;
            }
        }
        for i in (0..d / 4 * 4).step_by(4) {
            let mut j = 0;
            while j < i + 4 {
                // `j + 8 <= d` always holds here, and saves a check for each row
                if j < i && j + 8 <= d {
                    tile::<8>(x, d, i, j, a);
                    j += 8;
                } else {
                    tile::<4>(x, d, i, j, a);
                    j += 4;
                }
            }
        }
        for i in d / 4 * 4..d {
            for row in x.chunks_exact(d) {
                let v = row[i];
                for (s, &u) in a[i * d..][..=i].iter_mut().zip(row) {
                    *s += v * u;
                }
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
    let Some(l) = factor(&a, d) else { return 0.0 };
    let w = solve(&l, &b, d);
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
