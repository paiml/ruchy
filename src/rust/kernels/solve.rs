// The dense solvers of aprender-solve 0.82.0, as the interpreter calls them.
//
// An error is the number of its constructor in `SolveError`, and the field:
// `NotSquare` 0, `NotPositiveDefinite` 1, `WrongLength` 2, `Singular` 3,
// `NotTall` 4.

/// `n`, if `len` elements are an `n` by `n` matrix.
fn square(len: usize, n: u64) -> Option<usize> {
    let n = usize::try_from(n).ok()?;
    (n.checked_mul(n)? == len).then_some(n)
}

/// Both sizes, if `len` elements are a `rows` by `cols` matrix. Beside a
/// size of 0 the other has 32 bits at most.
fn sides(len: usize, rows: u64, cols: u64) -> Option<(usize, usize)> {
    if rows.min(cols) == 0 && rows.max(cols) > u64::from(u32::MAX) {
        return None;
    }
    let (rows, cols) = (usize::try_from(rows).ok()?, usize::try_from(cols).ok()?);
    (rows.checked_mul(cols)? == len).then_some((rows, cols))
}

/// The lower triangle `l` with `l * lᵀ = a`.
fn cholesky_f64(a: &[f64], n: u64) -> Given<Rc<Vec<f64>>> {
    let Some(n) = square(a.len(), n) else {
        return Ok(Err((0, 0)));
    };
    let mut l = blank(a.len(), 0.0f64)?;
    for i in 0..n {
        let (above, row) = l.split_at_mut(i * n);
        let row = &mut row[..n];
        let from = &a[i * n..][..n];
        for j in 0..i {
            let other = &above[j * n..][..n];
            let mut s = from[j];
            for (p, q) in row[..j].iter().zip(&other[..j]) {
                s -= p * q;
            }
            row[j] = s / other[j];
        }
        let mut d = from[i];
        for p in &row[..i] {
            d -= p * p;
        }
        if d.is_nan() || d <= 0.0 {
            return Ok(Err((1, i as u64)));
        }
        row[i] = d.sqrt();
    }
    Ok(Ok(Rc::new(l)))
}

/// The `x` with `l * lᵀ * x = b`.
fn cholesky_solve_f64(l: &[f64], b: &[f64], n: u64) -> Given<Rc<Vec<f64>>> {
    let Some(n) = square(l.len(), n) else {
        return Ok(Err((0, 0)));
    };
    if b.len() != n {
        return Ok(Err((2, 0)));
    }
    let mut x = own(b)?;
    for i in 0..n {
        let row = &l[i * n..][..n];
        let mut s = x[i];
        for (p, q) in row[..i].iter().zip(&x[..i]) {
            s -= p * q;
        }
        x[i] = s / row[i];
    }
    for i in (0..n).rev() {
        let mut s = x[i];
        for (row, q) in l[(i + 1) * n..].chunks_exact(n).zip(&x[i + 1..]) {
            s -= row[i] * q;
        }
        x[i] = s / l[i * n + i];
    }
    Ok(Ok(Rc::new(x)))
}

/// `s` less the products of the elements of `x` and `y`.
fn less(mut s: f64, x: &[f32], y: &[f32]) -> f64 {
    for (p, q) in x.iter().zip(y) {
        s -= f64::from(*p) * f64::from(*q);
    }
    s
}

/// The lower triangle `l` with `l * lᵀ = a`. A NaN on the diagonal is no
/// error here.
fn cholesky_f32(a: &[f32], n: u64) -> Given<Floats> {
    let Some(n) = square(a.len(), n) else {
        return Ok(Err((0, 0)));
    };
    let mut l = blank(a.len(), 0.0f32)?;
    for j in 0..n {
        let done = &l[j * n..][..j];
        let d = less(f64::from(a[j * n + j]), done, done);
        if d <= 0.0 {
            return Ok(Err((1, j as u64)));
        }
        let d = d.sqrt() as f32;
        l[j * n + j] = d;
        let inverse = 1.0 / f64::from(d);
        for i in j + 1..n {
            let s = less(f64::from(a[i * n + j]), &l[i * n..][..j], &l[j * n..][..j]);
            l[i * n + j] = (s * inverse) as f32;
        }
    }
    Ok(Ok(Rc::new(l)))
}

/// The `x` with `l * lᵀ * x = b`.
fn cholesky_solve_f32(l: &[f32], b: &[f32], n: u64) -> Given<Floats> {
    let Some(n) = square(l.len(), n) else {
        return Ok(Err((0, 0)));
    };
    if b.len() != n {
        return Ok(Err((2, 0)));
    }
    let mut x = own(b)?;
    for i in 0..n {
        let s = less(f64::from(x[i]), &l[i * n..][..i], &x[..i]);
        x[i] = (s / f64::from(l[i * n + i])) as f32;
    }
    for i in (0..n).rev() {
        let mut s = f64::from(x[i]);
        for j in i + 1..n {
            s -= f64::from(l[j * n + i]) * f64::from(x[j]);
        }
        x[i] = (s / f64::from(l[i * n + i])) as f32;
    }
    Ok(Ok(Rc::new(x)))
}

/// `l` below the diagonal and `u` from it on, the row of `a` that each row
/// comes from, and the size.
type Lu = (Vec<f32>, Vec<usize>, usize);

/// The factors of `a` with its rows in another order.
fn lu_factor_f32(a: &[f32], n: u64) -> Given<Lu> {
    let Some(n) = square(a.len(), n) else {
        return Ok(Err((0, 0)));
    };
    let mut lu = own(a)?;
    let mut from = room(n)?;
    from.extend(0..n);
    for k in 0..n {
        let (mut most, mut row) = (lu[k * n + k].abs(), k);
        for i in k + 1..n {
            let size = lu[i * n + k].abs();
            if size > most {
                (most, row) = (size, i);
            }
        }
        if most < f32::EPSILON * 1e3 {
            return Ok(Err((3, k as u64)));
        }
        if row != k {
            from.swap(k, row);
            for j in 0..n {
                lu.swap(k * n + j, row * n + j);
            }
        }
        let pivot = lu[k * n + k];
        for i in k + 1..n {
            let factor = lu[i * n + k] / pivot;
            lu[i * n + k] = factor;
            for j in k + 1..n {
                lu[i * n + j] -= factor * lu[k * n + j];
            }
        }
    }
    Ok(Ok((lu, from, n)))
}

/// The `x` with `a * x = b`.
fn lu_solve_f32(a: &[f32], b: &[f32], n: u64) -> Given<Floats> {
    let (lu, from, n) = match lu_factor_f32(a, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    if b.len() != n {
        return Ok(Err((2, 0)));
    }
    let mut x = room(n)?;
    x.extend(from.iter().map(|k| b[*k]));
    for i in 1..n {
        let mut s = x[i];
        for j in 0..i {
            s -= lu[i * n + j] * x[j];
        }
        x[i] = s;
    }
    for i in (0..n).rev() {
        let mut s = x[i];
        for j in i + 1..n {
            s -= lu[i * n + j] * x[j];
        }
        x[i] = s / lu[i * n + i];
    }
    Ok(Ok(Rc::new(x)))
}

/// The lower factor of `a`, with ones on its diagonal.
fn lu_l_f32(a: &[f32], n: u64) -> Given<Floats> {
    let (mut l, _, n) = match lu_factor_f32(a, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    for i in 0..n {
        l[i * n + i] = 1.0;
        l[i * n + i + 1..][..n - i - 1].fill(0.0);
    }
    Ok(Ok(Rc::new(l)))
}

/// The upper factor of `a`.
fn lu_u_f32(a: &[f32], n: u64) -> Given<Floats> {
    let (mut u, _, n) = match lu_factor_f32(a, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    for i in 0..n {
        u[i * n..][..i].fill(0.0);
    }
    Ok(Ok(Rc::new(u)))
}

/// The order of the rows as a matrix `p` with `p * a = l * u`.
fn lu_p_f32(a: &[f32], n: u64) -> Given<Floats> {
    let (mut p, from, n) = match lu_factor_f32(a, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    p.fill(0.0);
    for (i, k) in from.iter().enumerate() {
        p[i * n + k] = 1.0;
    }
    Ok(Ok(Rc::new(p)))
}

/// `r` with the reflections below its diagonal, the factor of each
/// reflection, and both sizes.
type Qr = (Vec<f32>, Vec<f32>, usize, usize);

/// Reflects column `j` of `x`, whose rows have `width` elements: `v` is the
/// reflection below its first element, `tau` its factor.
fn reflect(v: &[f32], tau: f32, x: &mut [f32], width: usize, j: usize) {
    let mut dot = f64::from(x[j]);
    for (v, row) in v.iter().zip(x[width..].chunks_exact(width)) {
        dot += f64::from(*v) * f64::from(row[j]);
    }
    dot *= f64::from(tau);
    x[j] -= dot as f32;
    for (v, row) in v.iter().zip(x[width..].chunks_exact_mut(width)) {
        row[j] -= (f64::from(*v) * dot) as f32;
    }
}

/// Column `k` of `qr` below the diagonal.
fn reflection(qr: &[f32], n: usize, k: usize) -> Result<Vec<f32>, Fault> {
    let rows = qr[(k + 1) * n..].chunks_exact(n);
    let mut v = room(rows.len())?;
    v.extend(rows.map(|row| row[k]));
    Ok(v)
}

/// The reflections that make the `m` by `n` matrix `a` upper triangular.
fn qr_factor_f32(a: &[f32], m: u64, n: u64) -> Given<Qr> {
    if m < n {
        return Ok(Err((4, 0)));
    }
    let Some((m, n)) = sides(a.len(), m, n) else {
        return Ok(Err((2, 0)));
    };
    let mut qr = own(a)?;
    let mut tau = blank(n, 0.0f32)?;
    for k in 0..n {
        let mut squares = 0.0f64;
        for i in k..m {
            squares += f64::from(qr[i * n + k]) * f64::from(qr[i * n + k]);
        }
        let norm = squares.sqrt();
        if norm < f64::from(f32::EPSILON) {
            continue;
        }
        let alpha = f64::from(qr[k * n + k]);
        let beta = if alpha >= 0.0 { -norm } else { norm };
        tau[k] = ((beta - alpha) / beta) as f32;
        let scale = 1.0 / (alpha - beta);
        for i in k + 1..m {
            qr[i * n + k] = (f64::from(qr[i * n + k]) * scale) as f32;
        }
        let v = reflection(&qr, n, k)?;
        for j in k + 1..n {
            reflect(&v, tau[k], &mut qr[k * n..], n, j);
        }
        qr[k * n + k] = beta as f32;
    }
    Ok(Ok((qr, tau, m, n)))
}

/// The upper triangle `r`, `n` by `n`, with `q * r = a`.
fn qr_r_f32(a: &[f32], m: u64, n: u64) -> Given<Floats> {
    let (mut r, _, _, n) = match qr_factor_f32(a, m, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    r.truncate(n * n);
    for i in 0..n {
        r[i * n..][..i].fill(0.0);
    }
    Ok(Ok(Rc::new(r)))
}

/// The `m` by `m` matrix `q` with `q * r = a`.
fn qr_q_f32(a: &[f32], m: u64, n: u64) -> Given<Floats> {
    let (qr, tau, m, n) = match qr_factor_f32(a, m, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    let mut q = blank(m.checked_mul(m).ok_or(Fault::Memory)?, 0.0f32)?;
    for i in 0..m {
        q[i * m + i] = 1.0;
    }
    for k in (0..n)
        .rev()
        .filter(|k| tau[*k].abs() >= f32::EPSILON || tau[*k].is_nan())
    {
        let v = reflection(&qr, n, k)?;
        for j in k..m {
            reflect(&v, tau[k], &mut q[k * m..], m, j);
        }
    }
    Ok(Ok(Rc::new(q)))
}

/// The `x` with the least `a * x - b`.
fn qr_solve_f32(a: &[f32], m: u64, n: u64, b: &[f32]) -> Given<Floats> {
    let (qr, tau, m, n) = match qr_factor_f32(a, m, n)? {
        Ok(factors) => factors,
        Err(e) => return Ok(Err(e)),
    };
    if b.len() != m {
        return Ok(Err((2, 0)));
    }
    let mut x = own(b)?;
    for k in (0..n).filter(|k| tau[*k].abs() >= f32::EPSILON || tau[*k].is_nan()) {
        reflect(&reflection(&qr, n, k)?, tau[k], &mut x[k..], 1, 0);
    }
    for i in (0..n).rev() {
        let s = less(f64::from(x[i]), &qr[i * n..][i + 1..n], &x[i + 1..n]);
        let d = f64::from(qr[i * n + i]);
        if d.abs() < f64::from(f32::EPSILON) {
            return Ok(Err((3, i as u64)));
        }
        x[i] = (s / d) as f32;
    }
    x.truncate(n);
    Ok(Ok(Rc::new(x)))
}

/// The sum of the products of the elements of `x` and `y`.
fn dot_f32(x: &[f32], y: &[f32]) -> f32 {
    let mut s = 0.0f32;
    for (p, q) in x.iter().zip(y) {
        s += p * q;
    }
    s
}

/// `alpha * a * aᵀ + beta * c`, for `a` with `n` rows of `k`.
fn syrk_f32(a: &[f32], n: u64, k: u64, alpha: f32, beta: f32, c: &[f32]) -> Given<Floats> {
    let (Some((n, k)), Some(_)) = (sides(a.len(), n, k), sides(c.len(), n, n)) else {
        return Ok(Err((2, 0)));
    };
    let mut c = own(c)?;
    c.iter_mut().for_each(|x| *x *= beta);
    for i in 0..n {
        for j in 0..=i {
            let update = alpha * dot_f32(&a[i * k..][..k], &a[j * k..][..k]);
            c[i * n + j] += update;
            if i != j {
                c[j * n + i] += update;
            }
        }
    }
    Ok(Ok(Rc::new(c)))
}

/// `alpha * (a * bᵀ + b * aᵀ) + beta * c`, for `a` and `b` with `n` rows
/// of `k`.
fn syr2k_f32(
    a: &[f32],
    b: &[f32],
    n: u64,
    k: u64,
    alpha: f32,
    beta: f32,
    c: &[f32],
) -> Given<Floats> {
    let (Some((n, k)), Some(_)) = (sides(a.len(), n, k), sides(c.len(), n, n)) else {
        return Ok(Err((2, 0)));
    };
    if b.len() != a.len() {
        return Ok(Err((2, 0)));
    }
    let mut c = own(c)?;
    c.iter_mut().for_each(|x| *x *= beta);
    for i in 0..n {
        for j in 0..=i {
            let one = dot_f32(&a[i * k..][..k], &b[j * k..][..k]);
            let update = alpha * (one + dot_f32(&b[i * k..][..k], &a[j * k..][..k]));
            c[i * n + j] += update;
            if i != j {
                c[j * n + i] += update;
            }
        }
    }
    Ok(Ok(Rc::new(c)))
}

/// `alpha * l * b`, for the lower triangle `l` of `a` and `b` with `n`
/// rows of `nrhs`.
fn trmm_f32(a: &[f32], n: u64, nrhs: u64, alpha: f32, b: &[f32]) -> Given<Floats> {
    let (Some(_), Some((n, nrhs))) = (sides(a.len(), n, n), sides(b.len(), n, nrhs)) else {
        return Ok(Err((2, 0)));
    };
    let mut out = blank(b.len(), 0.0f32)?;
    for i in 0..n {
        for j in 0..=i {
            let x = alpha * a[i * n + j];
            for (o, y) in out[i * nrhs..][..nrhs]
                .iter_mut()
                .zip(&b[j * nrhs..][..nrhs])
            {
                *o += x * y;
            }
        }
    }
    Ok(Ok(Rc::new(out)))
}

/// `alpha * a * b + beta * c`, for `a` with `n` rows of `n`, `b` and `c`
/// with `n` of `m`.
fn symm_f32(
    a: &[f32],
    b: &[f32],
    n: u64,
    m: u64,
    alpha: f32,
    beta: f32,
    c: &[f32],
) -> Given<Floats> {
    let (Some(_), Some((n, m))) = (sides(a.len(), n, n), sides(c.len(), n, m)) else {
        return Ok(Err((2, 0)));
    };
    if b.len() != c.len() {
        return Ok(Err((2, 0)));
    }
    let mut c = own(c)?;
    for i in 0..n {
        for j in 0..m {
            let mut s = 0.0f32;
            for p in 0..n {
                s += a[i * n + p] * b[p * m + j];
            }
            c[i * m + j] = alpha * s + beta * c[i * m + j];
        }
    }
    Ok(Ok(Rc::new(c)))
}

/// The `x` with `t * x = b`, for the lower or the upper triangle `t` of
/// `a`, with ones on its diagonal if `ones`.
fn trsm_f32(a: &[f32], n: u64, nrhs: u64, upper: bool, ones: bool, b: &[f32]) -> Given<Floats> {
    let (Some(_), Some((n, nrhs))) = (sides(a.len(), n, n), sides(b.len(), n, nrhs)) else {
        return Ok(Err((2, 0)));
    };
    let mut x = own(b)?;
    // Without rows there may be 2^32 columns.
    for column in 0..if n == 0 { 0 } else { nrhs } {
        for step in 0..n {
            let i = if upper { n - 1 - step } else { step };
            let known = if upper { i + 1..n } else { 0..i };
            let mut s = x[i * nrhs + column];
            for j in known {
                s -= a[i * n + j] * x[j * nrhs + column];
            }
            if !ones {
                let d = a[i * n + i];
                if d.abs() < f32::EPSILON {
                    return Ok(Err((3, i as u64)));
                }
                s /= d;
            }
            x[i * nrhs + column] = s;
        }
    }
    Ok(Ok(Rc::new(x)))
}
