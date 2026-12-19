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
    if body.contains("lu_l_f32(") || body.contains("lu_u_f32(") || body.contains("lu_p_f32(") {
        rt.push_str(RUNTIME_LU_PARTS);
    }
    if body.contains("syrk_f32(")
        || body.contains("syr2k_f32(")
        || body.contains("trmm_f32(")
        || body.contains("symm_f32(")
        || body.contains("trsm_f32(")
    {
        rt.push_str(RUNTIME_BLAS3);
    }
    if body.contains("qr_r_f32(") || body.contains("qr_q_f32(") || body.contains("qr_solve_f32(") {
        rt.push_str(RUNTIME_QR);
    }
}

pub(crate) const RUNTIME_LU_PARTS: &str = r##"
fn lu_factor_f32(a: &[f32], n: usize) -> Result<(Vec<f32>, Vec<usize>), (u32, u64)> {
    if n == 0 { return Err((0, 0)); }
    let Some(nn) = n.checked_mul(n) else { return Err((0, 0)); };
    if a.len() != nn { return Err((0, 0)); }
    let mut lu = a.to_vec();
    let mut piv: Vec<usize> = (0..n).collect();
    for k in 0..n {
        let mut max_row = k;
        let mut max_val = lu[k * n + k].abs();
        for i in (k + 1)..n {
            let v = lu[i * n + k].abs();
            if v > max_val { max_val = v; max_row = i; }
        }
        if max_val == 0.0 || !max_val.is_finite() { return Err((3, k as u64)); }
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
    Ok((lu, piv))
}

fn lu_l_f32(a: &[f32], n_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    let (lu, _) = match lu_factor_f32(a, n) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    let mut l = vec![0.0f32; n * n];
    for i in 0..n {
        l[i * n + i] = 1.0;
        for j in 0..i { l[i * n + j] = lu[i * n + j]; }
    }
    Ok(Ok(Rc::new(l)))
}

fn lu_u_f32(a: &[f32], n_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    let (lu, _) = match lu_factor_f32(a, n) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    let mut u = vec![0.0f32; n * n];
    for i in 0..n {
        for j in i..n { u[i * n + j] = lu[i * n + j]; }
    }
    Ok(Ok(Rc::new(u)))
}

fn lu_p_f32(a: &[f32], n_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    let (_, piv) = match lu_factor_f32(a, n) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    let mut p = vec![0.0f32; n * n];
    for i in 0..n { p[i * n + piv[i]] = 1.0; }
    Ok(Ok(Rc::new(p)))
}
"##;

pub(crate) const RUNTIME_QR: &str = r##"
fn qr_householder_f32(a: &[f32], m: usize, n: usize) -> Result<(Vec<f32>, Vec<f32>), (u32, u64)> {
    if m == 0 || n == 0 { return Err((0, 0)); }
    if m < n { return Err((4, 0)); }
    let Some(mn) = m.checked_mul(n) else { return Err((0, 0)); };
    if a.len() != mn { return Err((2, 0)); }
    let mut r = a.to_vec();
    let mut q = vec![0.0f32; m * m];
    for i in 0..m { q[i * m + i] = 1.0; }
    for k in 0..n {
        let mut norm_sq = 0.0f64;
        for i in k..m { norm_sq += f64::from(r[i * n + k]).powi(2); }
        let norm = norm_sq.sqrt();
        if norm == 0.0 { continue; }
        let alpha = if r[k * n + k] >= 0.0 { -norm } else { norm };
        let mut v = vec![0.0f64; m - k];
        v[0] = f64::from(r[k * n + k]) - alpha;
        for i in (k + 1)..m { v[i - k] = f64::from(r[i * n + k]); }
        let v_norm_sq: f64 = v.iter().map(|x| x * x).sum();
        if v_norm_sq == 0.0 { continue; }
        let beta = 2.0 / v_norm_sq;
        for j in k..n {
            let mut dot = 0.0f64;
            for i in k..m { dot += v[i - k] * f64::from(r[i * n + j]); }
            for i in k..m { r[i * n + j] = (f64::from(r[i * n + j]) - beta * v[i - k] * dot) as f32; }
        }
        for i in 0..m {
            let mut dot = 0.0f64;
            for j in k..m { dot += f64::from(q[i * m + j]) * v[j - k]; }
            for j in k..m { q[i * m + j] = (f64::from(q[i * m + j]) - beta * dot * v[j - k]) as f32; }
        }
    }
    Ok((q, r))
}

fn qr_r_f32(a: &[f32], m_u: u64, n_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let m = usize::try_from(m_u).map_err(|_| Fault::Memory)?;
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    let (_, r) = match qr_householder_f32(a, m, n) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    Ok(Ok(Rc::new(r)))
}

fn qr_q_f32(a: &[f32], m_u: u64, n_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let m = usize::try_from(m_u).map_err(|_| Fault::Memory)?;
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    let (q, _) = match qr_householder_f32(a, m, n) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    Ok(Ok(Rc::new(q)))
}

fn qr_solve_f32(a: &[f32], m_u: u64, n_u: u64, b: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let m = usize::try_from(m_u).map_err(|_| Fault::Memory)?;
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    if b.len() != m { return Ok(Err((2, 0))); }
    let (q, r) = match qr_householder_f32(a, m, n) { Ok(v) => v, Err(e) => return Ok(Err(e)) };
    // y = Q^T b
    let mut y = vec![0.0f64; n];
    for j in 0..n {
        let mut s = 0.0f64;
        for i in 0..m { s += f64::from(q[i * m + j]) * f64::from(b[i]); }
        y[j] = s;
    }
    let mut x = vec![0.0f32; n];
    for i in (0..n).rev() {
        let diag = f64::from(r[i * n + i]);
        if diag == 0.0 || !diag.is_finite() { return Ok(Err((3, i as u64))); }
        let mut s = y[i];
        for k in (i + 1)..n { s -= f64::from(r[i * n + k]) * f64::from(x[k]); }
        x[i] = (s / diag) as f32;
    }
    Ok(Ok(Rc::new(x)))
}
"##;

const RUNTIME_BLAS3: &str = r##"
fn syrk_f32(a: &[f32], n_u: u64, k_u: u64, alpha: f32, beta: f32, c: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = match usize::try_from(n_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    let k = match usize::try_from(k_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    if n.checked_mul(k) != Some(a.len()) || n.checked_mul(n) != Some(c.len()) { return Ok(Err((2, 0))); }
    let mut out = vec![0.0f32; n * n];
    for i in 0..n {
        for j in 0..n {
            let mut sum = 0.0f32;
            for p in 0..k {
                sum += a[i * k + p] * a[j * k + p];
            }
            let v = alpha * sum + beta * c[i * n + j];
            out[i * n + j] = if v.is_nan() { f32::NAN } else { v };
        }
    }
    Ok(Ok(Rc::new(out)))
}

fn syr2k_f32(a: &[f32], b: &[f32], n_u: u64, k_u: u64, alpha: f32, beta: f32, c: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let n = match usize::try_from(n_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    let k = match usize::try_from(k_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    if n.checked_mul(k) != Some(a.len()) || n.checked_mul(k) != Some(b.len()) || n.checked_mul(n) != Some(c.len()) {
        return Ok(Err((2, 0)));
    }
    let mut out = vec![0.0f32; n * n];
    for i in 0..n {
        for j in 0..n {
            let mut sum = 0.0f32;
            for p in 0..k {
                sum += a[i * k + p] * b[j * k + p] + b[i * k + p] * a[j * k + p];
            }
            let v = alpha * sum + beta * c[i * n + j];
            out[i * n + j] = if v.is_nan() { f32::NAN } else { v };
        }
    }
    Ok(Ok(Rc::new(out)))
}

fn trmm_f32(a: &[f32], m_u: u64, n_u: u64, alpha: f32, b: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let m = match usize::try_from(m_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    let n = match usize::try_from(n_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    if m.checked_mul(m) != Some(a.len()) || m.checked_mul(n) != Some(b.len()) { return Ok(Err((2, 0))); }
    let mut out = vec![0.0f32; m * n];
    for i in 0..m {
        for j in 0..n {
            let mut sum = 0.0f32;
            for k in 0..=i {
                sum += a[i * m + k] * b[k * n + j];
            }
            let v = alpha * sum;
            out[i * n + j] = if v.is_nan() { f32::NAN } else { v };
        }
    }
    Ok(Ok(Rc::new(out)))
}

fn symm_f32(a: &[f32], b: &[f32], m_u: u64, n_u: u64, alpha: f32, beta: f32, c: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let m = match usize::try_from(m_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    let n = match usize::try_from(n_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    if m.checked_mul(m) != Some(a.len()) || m.checked_mul(n) != Some(b.len()) || m.checked_mul(n) != Some(c.len()) {
        return Ok(Err((2, 0)));
    }
    let mut out = vec![0.0f32; m * n];
    for i in 0..m {
        for j in 0..n {
            let mut sum = 0.0f32;
            for k in 0..m {
                let aij = if i >= k { a[i * m + k] } else { a[k * m + i] };
                sum += aij * b[k * n + j];
            }
            let v = alpha * sum + beta * c[i * n + j];
            out[i * n + j] = if v.is_nan() { f32::NAN } else { v };
        }
    }
    Ok(Ok(Rc::new(out)))
}

fn trsm_f32(a: &[f32], m_u: u64, n_u: u64, upper: bool, unit_diag: bool, b: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let m = match usize::try_from(m_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    let n = match usize::try_from(n_u) { Ok(v) => v, Err(_) => return Ok(Err((2, 0))) };
    if m.checked_mul(m) != Some(a.len()) || m.checked_mul(n) != Some(b.len()) { return Ok(Err((2, 0))); }
    let mut x = b.to_vec();
    if !upper {
        for i in 0..m {
            let diag = if unit_diag { 1.0f32 } else { a[i * m + i] };
            if !unit_diag && diag == 0.0 { return Ok(Err((3, i as u64))); }
            for j in 0..n {
                let mut sum = x[i * n + j];
                for k in 0..i {
                    sum -= a[i * m + k] * x[k * n + j];
                }
                let v = if unit_diag { sum } else { sum / diag };
                x[i * n + j] = if v.is_nan() { f32::NAN } else { v };
            }
        }
    } else {
        for i in (0..m).rev() {
            let diag = if unit_diag { 1.0f32 } else { a[i * m + i] };
            if !unit_diag && diag == 0.0 { return Ok(Err((3, i as u64))); }
            for j in 0..n {
                let mut sum = x[i * n + j];
                for k in (i + 1)..m {
                    sum -= a[i * m + k] * x[k * n + j];
                }
                let v = if unit_diag { sum } else { sum / diag };
                x[i * n + j] = if v.is_nan() { f32::NAN } else { v };
            }
        }
    }
    Ok(Ok(Rc::new(x)))
}
"##;
