//! Demand-driven standalone Rust helpers for `aprender` numerical primitives.
//!
//! Emitted only when the transpiled Ruchy module calls the corresponding
//! built-in (`cholesky`, `cholesky_f32`, `cholesky_solve`, `cholesky_solve_f32`,
//! `lu_solve`), preserving zero third-party dependencies in transpiled output
//! while matching the interpreter's exact `SolveError` / `Fault` contracts:
//! `0 => NotSquare`, `1 => NotPositiveDefinite(k)`, `2 => WrongLength`,
//! `3 => Singular(k)`, `4 => NotTall`.

pub(crate) const RUNTIME_CHOLESKY: &str = r##"
fn cholesky_f64(a: &[f64], n: u64) -> Result<Result<Rc<Vec<f64>>, (u32, u64)>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    if n == 0 { return Ok(Err((0, 0))); }
    let nn = n.checked_mul(n).ok_or(Fault::Memory)?;
    if a.len() != nn { return Ok(Err((0, 0))); }
    let mut l = Vec::new();
    l.try_reserve_exact(nn).map_err(|_| Fault::Memory)?;
    l.resize(nn, 0.0f64);
    for i in 0..n {
        for j in 0..=i {
            let mut sum = a[i * n + j];
            for k in 0..j {
                sum -= l[i * n + k] * l[j * n + k];
            }
            if i == j {
                if !(sum > 0.0) || !sum.is_finite() {
                    return Ok(Err((1, i as u64)));
                }
                l[i * n + j] = sum.sqrt();
            } else {
                l[i * n + j] = sum / l[j * n + j];
            }
        }
    }
    Ok(Ok(Rc::new(l)))
}

fn cholesky_solve_f64(l: &[f64], b: &[f64], n: u64) -> Result<Result<Rc<Vec<f64>>, (u32, u64)>, Fault> {
    let n_u = usize::try_from(n).map_err(|_| Fault::Memory)?;
    let nn = n_u.checked_mul(n_u).ok_or(Fault::Memory)?;
    if n_u == 0 { return Ok(Err((0, 0))); }
    if l.len() != nn { return Ok(Err((0, 0))); }
    if b.len() != n_u { return Ok(Err((2, 0))); }
    let mut y = vec![0.0f64; n_u];
    for i in 0..n_u {
        let diag = l[i * n_u + i];
        if diag == 0.0 || !diag.is_finite() { return Ok(Err((3, i as u64))); }
        let mut s = b[i];
        for k in 0..i { s -= l[i * n_u + k] * y[k]; }
        y[i] = s / diag;
    }
    let mut x = vec![0.0f64; n_u];
    for i in (0..n_u).rev() {
        let mut s = y[i];
        for k in (i + 1)..n_u { s -= l[k * n_u + i] * x[k]; }
        x[i] = s / l[i * n_u + i];
    }
    Ok(Ok(Rc::new(x)))
}
"##;

pub(crate) const RUNTIME_CHOLESKY_F32: &str = r##"
fn cholesky_f32(a: &[f32], n: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    if n == 0 { return Ok(Err((0, 0))); }
    let nn = n.checked_mul(n).ok_or(Fault::Memory)?;
    if a.len() != nn { return Ok(Err((0, 0))); }
    let mut l = Vec::new();
    l.try_reserve_exact(nn).map_err(|_| Fault::Memory)?;
    l.resize(nn, 0.0f32);
    for i in 0..n {
        for j in 0..=i {
            let mut sum = a[i * n + j];
            for k in 0..j { sum -= l[i * n + k] * l[j * n + k]; }
            if i == j {
                if !(sum > 0.0) || !sum.is_finite() { return Ok(Err((1, i as u64))); }
                l[i * n + j] = sum.sqrt();
            } else {
                l[i * n + j] = sum / l[j * n + j];
            }
        }
    }
    Ok(Ok(Rc::new(l)))
}

fn cholesky_solve_f32(l: &[f32], b: &[f32], n: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n_u = usize::try_from(n).map_err(|_| Fault::Memory)?;
    let nn = n_u.checked_mul(n_u).ok_or(Fault::Memory)?;
    if n_u == 0 { return Ok(Err((0, 0))); }
    if l.len() != nn { return Ok(Err((0, 0))); }
    if b.len() != n_u { return Ok(Err((2, 0))); }
    let mut y = vec![0.0f32; n_u];
    for i in 0..n_u {
        let diag = l[i * n_u + i];
        if diag == 0.0 || !diag.is_finite() { return Ok(Err((3, i as u64))); }
        let mut s = b[i];
        for k in 0..i { s -= l[i * n_u + k] * y[k]; }
        y[i] = s / diag;
    }
    let mut x = vec![0.0f32; n_u];
    for i in (0..n_u).rev() {
        let mut s = y[i];
        for k in (i + 1)..n_u { s -= l[k * n_u + i] * x[k]; }
        x[i] = s / l[i * n_u + i];
    }
    Ok(Ok(Rc::new(x)))
}
"##;

pub(crate) const RUNTIME_LU: &str = r##"
fn lu_solve_f32(a: &[f32], b: &[f32], n: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = usize::try_from(n).map_err(|_| Fault::Memory)?;
    if n == 0 { return Ok(Err((0, 0))); }
    let nn = n.checked_mul(n).ok_or(Fault::Memory)?;
    if a.len() != nn { return Ok(Err((0, 0))); }
    if b.len() != n { return Ok(Err((2, 0))); }
    let mut lu = a.to_vec();
    let mut piv: Vec<usize> = (0..n).collect();
    for k in 0..n {
        let mut max_row = k;
        let mut max_val = lu[k * n + k].abs();
        for i in (k + 1)..n {
            let v = lu[i * n + k].abs();
            if v > max_val { max_val = v; max_row = i; }
        }
        if max_val == 0.0 || !max_val.is_finite() { return Ok(Err((3, k as u64))); }
        if max_row != k {
            piv.swap(k, max_row);
            for j in 0..n { lu.swap(k * n + j, max_row * n + j); }
        }
        for i in (k + 1)..n {
            lu[i * n + k] /= lu[k * n + k];
            let mult = lu[i * n + k];
            for j in (k + 1)..n { lu[i * n + j] -= mult * lu[k * n + j]; }
        }
    }
    let mut y = vec![0.0f32; n];
    for i in 0..n {
        let mut s = b[piv[i]];
        for k in 0..i { s -= lu[i * n + k] * y[k]; }
        y[i] = s;
    }
    let mut x = vec![0.0f32; n];
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in (i + 1)..n { s -= lu[i * n + k] * x[k]; }
        x[i] = s / lu[i * n + i];
    }
    Ok(Ok(Rc::new(x)))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("cholesky_f64(") || body.contains("cholesky_solve_f64(") {
        rt.push_str(RUNTIME_CHOLESKY);
    }
    if body.contains("cholesky_f32(") || body.contains("cholesky_solve_f32(") {
        rt.push_str(RUNTIME_CHOLESKY_F32);
    }
    if body.contains("lu_solve_f32(") {
        rt.push_str(RUNTIME_LU);
    }
}
