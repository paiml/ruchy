// Blocks of 128 rows; in each the sums by tiles of 4 x 4. The loss takes four rows.
use trueno_solve::cholesky_f64;

const D: usize = 16;

/// Rows `I..I + 4` and columns `J..J + W` of the sums, `U` rows of `x` at a time.
#[inline(never)]
fn tile<const I: usize, const J: usize, const W: usize, const U: usize>(
    x: &[[f64; D]],
    a: &mut [[f64; D]; D],
) {
    let mut s = [[0.0f64; W]; 4];
    for n in 0..4 {
        s[n].copy_from_slice(&a[I + n][J..J + W]);
    }
    let (turns, rest) = x.as_chunks::<U>();
    for rows in turns {
        let p0: &[f64; W] = rows[0][J..J + W].try_into().unwrap();
        for n in 0..4 {
            let v0 = rows[0][I + n];
            for j in 0..W {
                s[n][j] = s[n][j] + v0 * p0[j];
            }
        }
    }
    for row in rest {
        for n in 0..4 {
            for j in 0..W {
                s[n][j] += row[I + n] * row[J + j];
            }
        }
    }
    for n in 0..4 {
        a[I + n][J..J + W].copy_from_slice(&s[n]);
    }
}

/// The right-hand side, `R` rows at a time.
#[inline(never)]
fn side<const R: usize>(x: &[[f64; D]], y: &[f64], b: &mut [f64; D]) {
    let ((xs, rest), (ys, last)) = (x.as_chunks::<R>(), y.as_chunks::<R>());
    for (rows, ts) in xs.iter().zip(ys) {
        for i in 0..D {
            let mut t = b[i];
            for k in 0..R {
                t += rows[k][i] * ts[k];
            }
            b[i] = t;
        }
    }
    for (row, &t) in rest.iter().zip(last) {
        for i in 0..D {
            b[i] += row[i] * t;
        }
    }
}

#[inline(never)]
fn normal(x: &[[f64; D]], y: &[f64], a: &mut [[f64; D]; D], b: &mut [f64; D]) {
    for (x, y) in x.chunks(128).zip(y.chunks(128)) {
        side::<1>(x, y, b);
        tile::<0, 0, 4, 1>(x, a);
        tile::<4, 0, 4, 1>(x, a);
        tile::<4, 4, 4, 1>(x, a);
        tile::<8, 0, 4, 1>(x, a);
        tile::<8, 4, 4, 1>(x, a);
        tile::<8, 8, 4, 1>(x, a);
        tile::<12, 0, 4, 1>(x, a);
        tile::<12, 4, 4, 1>(x, a);
        tile::<12, 8, 4, 1>(x, a);
        tile::<12, 12, 4, 1>(x, a);
    }
}

#[inline(never)]
fn loss<const L: usize>(x: &[[f64; D]], y: &[f64], w: &[f64; D]) -> f64 {
    let mut loss = 0.0f64;
    let ((xs, rest), (ys, last)) = (x.as_chunks::<L>(), y.as_chunks::<L>());
    for (rows, ts) in xs.iter().zip(ys) {
        let mut p = [0.0f64; L];
        for i in 0..D {
            for k in 0..L {
                p[k] += rows[k][i] * w[i];
            }
        }
        for k in 0..L {
            let e = p[k] - ts[k];
            loss += e * e;
        }
    }
    for (row, &t) in rest.iter().zip(last) {
        let mut p = 0.0f64;
        for i in 0..D {
            p += row[i] * w[i];
        }
        let e = p - t;
        loss += e * e;
    }
    loss
}

fn fit(x: &[[f64; D]], y: &[f64], ridge: f64) -> f64 {
    let mut a = [[0.0f64; D]; D];
    let mut b = [0.0f64; D];
    for i in 0..D {
        a[i][i] = ridge;
    }
    normal(x, y, &mut a, &mut b);
    let l = cholesky_f64(a.as_flattened(), D);
    let w = l.and_then(|l| l.solve(&b)).unwrap_or_else(|_| vec![0.0; D]);
    let w: [f64; D] = w[..].try_into().unwrap();
    (loss::<4>(x, y, &w) / y.len() as f64).sqrt()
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
