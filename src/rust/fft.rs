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
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("fft_f32(")
        || body.contains("dft_f32(")
        || body.contains("rfft_f32(")
        || body.contains("irfft_f32(")
    {
        rt.push_str(RUNTIME_FFT);
    }
}
