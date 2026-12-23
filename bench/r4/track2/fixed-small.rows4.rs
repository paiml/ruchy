// The sums take four rows at a time, the loss eight.
use trueno_solve::cholesky_f64;

const D: usize = 8;

#[inline(never)]
fn normal(x: &[[f64; D]], y: &[f64], a: &mut [[f64; D]; D], b: &mut [f64; D]) {
    let (xs, xr) = x.as_chunks::<4>();
    let (ys, yr) = y.as_chunks::<4>();
    for (rows, ts) in xs.iter().zip(ys) {
        for i in 0..D {
            for k in 0..4 {
                b[i] += rows[k][i] * ts[k];
            }
        }
        for i in 0..D {
            for j in 0..=i {
                for k in 0..4 {
                    a[i][j] += rows[k][i] * rows[k][j];
                }
            }
        }
    }
    for (row, &t) in xr.iter().zip(yr) {
        for i in 0..D {
            b[i] += row[i] * t;
            for j in 0..=i {
                a[i][j] += row[i] * row[j];
            }
        }
    }
}

#[inline(never)]
fn loss(x: &[[f64; D]], y: &[f64], w: &[f64; D]) -> f64 {
    let mut loss = 0.0f64;
    let (xs, xr) = x.as_chunks::<8>();
    let (ys, yr) = y.as_chunks::<8>();
    for (rows, ts) in xs.iter().zip(ys) {
        let mut p = [0.0f64; 8];
        for i in 0..D {
            for k in 0..8 {
                p[k] += rows[k][i] * w[i];
            }
        }
        for k in 0..8 {
            let e = p[k] - ts[k];
            loss += e * e;
        }
    }
    for (row, &t) in xr.iter().zip(yr) {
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
    (loss(x, y, &w) / y.len() as f64).sqrt()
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
    let (x, _) = x.as_chunks::<8>();
    let mut acc = 0.0f64;
    for round in 0..40000 {
        acc += fit(x, &y, (round + 1) as f64);
    }
    println!("{acc:?}");
}
