//! Demand-driven standalone Rust helpers for `aprender-fft` built-ins
//! (`fft`, `ifft`, `rfft`, `irfft`, `dft`).
//!
//! Error codes match `type FftError := | NoSamples | NotPowerOfTwo Nat | LengthMismatch`:
//! `(0, 0) => NoSamples`, `(1, n) => NotPowerOfTwo(n)`, `(2, 0) => LengthMismatch`.

pub(crate) const RUNTIME_FFT: &str = r##"
fn dft_core(re: &[f32], im: &[f32], inverse: bool) -> (Vec<f32>, Vec<f32>) {
    let n = re.len();
    let sign = if inverse { 1.0f64 } else { -1.0f64 };
    let scale = if inverse { 1.0f64 / (n as f64) } else { 1.0f64 };
    let mut out_re = vec![0.0f32; n];
    let mut out_im = vec![0.0f32; n];
    for k in 0..n {
        let mut sr = 0.0f64;
        let mut si = 0.0f64;
        for j in 0..n {
            let angle = sign * 2.0 * std::f64::consts::PI * ((k * j) as f64) / (n as f64);
            let (s, c) = angle.sin_cos();
            let xr = f64::from(re[j]);
            let xi = f64::from(im[j]);
            sr += xr * c - xi * s;
            si += xr * s + xi * c;
        }
        let r = (sr * scale) as f32;
        let i = (si * scale) as f32;
        out_re[k] = if r.is_nan() { f32::NAN } else { r };
        out_im[k] = if i.is_nan() { f32::NAN } else { i };
    }
    (out_re, out_im)
}

fn fft_f32(re: &[f32], im: &[f32], inverse: bool) -> Result<Result<(Rc<Vec<f32>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if re.len() != im.len() { return Ok(Err((2, 0))); }
    let n = re.len();
    if n == 0 { return Ok(Err((0, 0))); }
    if !n.is_power_of_two() { return Ok(Err((1, n as u64))); }
    let (ore, oim) = dft_core(re, im, inverse);
    Ok(Ok((Rc::new(ore), Rc::new(oim))))
}

fn dft_f32(re: &[f32], im: &[f32], inverse: bool) -> Result<Result<(Rc<Vec<f32>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if re.len() != im.len() { return Ok(Err((2, 0))); }
    if re.is_empty() { return Ok(Err((0, 0))); }
    let (ore, oim) = dft_core(re, im, inverse);
    Ok(Ok((Rc::new(ore), Rc::new(oim))))
}

fn rfft_f32(x: &[f32]) -> Result<Result<(Rc<Vec<f32>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    let n = x.len();
    if n == 0 { return Ok(Err((0, 0))); }
    if n > 1 && n % 2 != 0 { return Ok(Err((1, n as u64))); }
    let zeros = vec![0.0f32; n];
    let (ore, oim) = dft_core(x, &zeros, false);
    let half = n / 2 + 1;
    Ok(Ok((Rc::new(ore[..half].to_vec()), Rc::new(oim[..half].to_vec()))))
}

fn irfft_f32(re: &[f32], im: &[f32], n_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    if re.len() != im.len() { return Ok(Err((2, 0))); }
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    if n == 0 { return Ok(Err((0, 0))); }
    if n > 1 && n % 2 != 0 { return Ok(Err((1, n as u64))); }
    let half = n / 2 + 1;
    if re.len() != half { return Ok(Err((2, 0))); }
    let mut full_re = vec![0.0f32; n];
    let mut full_im = vec![0.0f32; n];
    for k in 0..half {
        full_re[k] = re[k];
        full_im[k] = im[k];
    }
    for k in 1..(n - half + 1) {
        full_re[n - k] = re[k];
        full_im[n - k] = -im[k];
    }
    let (ore, _) = dft_core(&full_re, &full_im, true);
    Ok(Ok(Rc::new(ore)))
}


fn fft_radix2(re: &[f32], im: &[f32], inverse: bool) -> (Vec<f32>, Vec<f32>) {
    let n = re.len();
    let mut r = re.to_vec();
    let mut i = im.to_vec();
    let mut j = 0usize;
    for k in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if k < j {
            r.swap(k, j);
            i.swap(k, j);
        }
    }
    let sign = if inverse { 1.0f64 } else { -1.0f64 };
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let step = sign * 2.0 * std::f64::consts::PI / (len as f64);
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let (s, c) = if k == 0 {
                    (0.0f64, 1.0f64)
                } else {
                    (step * (k as f64)).sin_cos()
                };
                let (wr, wi) = (c as f32, s as f32);
                let ur = r[start + k];
                let ui = i[start + k];
                let vr = r[start + k + half] * wr - i[start + k + half] * wi;
                let vi = r[start + k + half] * wi + i[start + k + half] * wr;
                r[start + k] = ur + vr;
                i[start + k] = ui + vi;
                r[start + k + half] = ur - vr;
                i[start + k + half] = ui - vi;
            }
        }
        len <<= 1;
    }
    if inverse {
        let inv_n = 1.0f32 / (n as f32);
        for k in 0..n {
            r[k] *= inv_n;
            i[k] *= inv_n;
        }
    }
    for k in 0..n {
        if r[k].is_nan() { r[k] = f32::NAN; }
        if i[k].is_nan() { i[k] = f32::NAN; }
    }
    (r, i)
}

fn fft2_f32(re: &[f32], im: &[f32], nx_u: u64, ny_u: u64) -> Result<Result<(Rc<Vec<f32>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if re.len() != im.len() { return Ok(Err((2, 0))); }
    if nx_u == 0 || ny_u == 0 { return Ok(Err((0, 0))); }
    let Some(prod) = nx_u.checked_mul(ny_u) else { return Ok(Err((2, 0))); };
    if prod != re.len() as u64 { return Ok(Err((2, 0))); }
    if !nx_u.is_power_of_two() { return Ok(Err((1, nx_u))); }
    if !ny_u.is_power_of_two() { return Ok(Err((1, ny_u))); }
    let (nx, ny) = (nx_u as usize, ny_u as usize);
    let mut cur_re = re.to_vec();
    let mut cur_im = im.to_vec();
    // Transform rows (length nx)
    for y in 0..ny {
        let base = y * nx;
        let (r, i) = fft_radix2(&cur_re[base..base + nx], &cur_im[base..base + nx], false);
        cur_re[base..base + nx].copy_from_slice(&r);
        cur_im[base..base + nx].copy_from_slice(&i);
    }
    // Transform columns (length ny)
    let mut col_re = vec![0.0f32; ny];
    let mut col_im = vec![0.0f32; ny];
    for x in 0..nx {
        for y in 0..ny {
            col_re[y] = cur_re[y * nx + x];
            col_im[y] = cur_im[y * nx + x];
        }
        let (r, i) = fft_radix2(&col_re, &col_im, false);
        for y in 0..ny {
            cur_re[y * nx + x] = r[y];
            cur_im[y * nx + x] = i[y];
        }
    }
    Ok(Ok((Rc::new(cur_re), Rc::new(cur_im))))
}

fn fft3_f32(re: &[f32], im: &[f32], nx_u: u64, ny_u: u64, nz_u: u64, inverse: bool) -> Result<Result<(Rc<Vec<f32>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if re.len() != im.len() { return Ok(Err((2, 0))); }
    if nx_u == 0 || ny_u == 0 || nz_u == 0 { return Ok(Err((0, 0))); }
    let Some(prod) = nx_u.checked_mul(ny_u).and_then(|p| p.checked_mul(nz_u)) else { return Ok(Err((2, 0))); };
    if prod != re.len() as u64 { return Ok(Err((2, 0))); }
    if !nx_u.is_power_of_two() { return Ok(Err((1, nx_u))); }
    if !ny_u.is_power_of_two() { return Ok(Err((1, ny_u))); }
    if !nz_u.is_power_of_two() { return Ok(Err((1, nz_u))); }
    let (nx, ny, nz) = (nx_u as usize, ny_u as usize, nz_u as usize);
    let mut cur_re = re.to_vec();
    let mut cur_im = im.to_vec();
    // Axis Z
    for x in 0..nx {
        for y in 0..ny {
            let base = (x * ny + y) * nz;
            let (r, i) = fft_radix2(&cur_re[base..base + nz], &cur_im[base..base + nz], inverse);
            cur_re[base..base + nz].copy_from_slice(&r);
            cur_im[base..base + nz].copy_from_slice(&i);
        }
    }
    // Axis Y
    let mut buf_re = vec![0.0f32; ny];
    let mut buf_im = vec![0.0f32; ny];
    for x in 0..nx {
        for z in 0..nz {
            for y in 0..ny {
                let idx = (x * ny + y) * nz + z;
                buf_re[y] = cur_re[idx];
                buf_im[y] = cur_im[idx];
            }
            let (r, i) = fft_radix2(&buf_re, &buf_im, inverse);
            for y in 0..ny {
                let idx = (x * ny + y) * nz + z;
                cur_re[idx] = r[y];
                cur_im[idx] = i[y];
            }
        }
    }
    // Axis X
    let mut x_re = vec![0.0f32; nx];
    let mut x_im = vec![0.0f32; nx];
    for y in 0..ny {
        for z in 0..nz {
            for x in 0..nx {
                let idx = (x * ny + y) * nz + z;
                x_re[x] = cur_re[idx];
                x_im[x] = cur_im[idx];
            }
            let (r, i) = fft_radix2(&x_re, &x_im, inverse);
            for x in 0..nx {
                let idx = (x * ny + y) * nz + z;
                cur_re[idx] = r[x];
                cur_im[idx] = i[x];
            }
        }
    }
    Ok(Ok((Rc::new(cur_re), Rc::new(cur_im))))
}

fn fft_batched_f32(re: &[f32], im: &[f32], n_u: u64, count_u: u64, inverse: bool) -> Result<Result<(Rc<Vec<f32>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if re.len() != im.len() { return Ok(Err((2, 0))); }
    if n_u == 0 { return Ok(Err((0, 0))); }
    if !n_u.is_power_of_two() { return Ok(Err((1, n_u))); }
    if count_u == 0 {
        return if re.is_empty() { Ok(Ok((Rc::new(Vec::new()), Rc::new(Vec::new())))) } else { Ok(Err((2, 0))) };
    }
    let Some(prod) = n_u.checked_mul(count_u) else { return Ok(Err((2, 0))); };
    if prod != re.len() as u64 { return Ok(Err((2, 0))); }
    let (n, count) = (n_u as usize, count_u as usize);
    let mut out_re = vec![0.0f32; re.len()];
    let mut out_im = vec![0.0f32; im.len()];
    for b in 0..count {
        let base = b * n;
        let (r, i) = fft_radix2(&re[base..base + n], &im[base..base + n], inverse);
        out_re[base..base + n].copy_from_slice(&r);
        out_im[base..base + n].copy_from_slice(&i);
    }
    Ok(Ok((Rc::new(out_re), Rc::new(out_im))))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("fft_f32(")
        || body.contains("dft_f32(")
        || body.contains("rfft_f32(")
        || body.contains("irfft_f32(")
        || body.contains("fft2_f32(")
        || body.contains("fft3_f32(")
        || body.contains("fft_batched_f32(")
    {
        rt.push_str(RUNTIME_FFT);
    }
}
