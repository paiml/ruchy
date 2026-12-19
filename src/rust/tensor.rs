//! Demand-driven standalone Rust helpers for `aprender-tensor` built-ins
//! (`tensor`, `reshape`, `matmul`, `batch_matmul`, `outer`, `trace`).
//!
//! Error codes match `type TensorError := | DataLength | ShapeMismatch
//! | BadSubscript | SizeMismatch`:
//! `0=DataLength`, `1=ShapeMismatch`, `2=BadSubscript`, `3=SizeMismatch`.

pub(crate) const RUNTIME_TENSOR: &str = r##"
fn shape_numel(shape: &[u64]) -> Option<usize> {
    let mut acc: usize = 1;
    for &d in shape {
        let d = usize::try_from(d).ok()?;
        acc = acc.checked_mul(d)?;
    }
    Some(acc)
}

fn clean_f32_vec(v: &[f32]) -> Rc<Vec<f32>> {
    Rc::new(v.iter().map(|&x| if x.is_nan() { f32::NAN } else { x }).collect())
}

fn tensor_f32(shape: &[u64], data: &[f32]) -> Result<Result<Rc<Vec<f32>>, u32>, Fault> {
    if shape_numel(shape) != Some(data.len()) { return Ok(Err(0)); }
    Ok(Ok(clean_f32_vec(data)))
}

fn reshape_f32(shape: &[u64], data: &[f32], new_shape: &[u64]) -> Result<Result<Rc<Vec<f32>>, u32>, Fault> {
    if shape_numel(shape) != Some(data.len()) { return Ok(Err(0)); }
    if shape_numel(new_shape) != Some(data.len()) { return Ok(Err(1)); }
    Ok(Ok(clean_f32_vec(data)))
}

fn matmul_f32(sa: &[u64], a: &[f32], sb: &[u64], b: &[f32]) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<f32>>), u32>, Fault> {
    if shape_numel(sa) != Some(a.len()) || shape_numel(sb) != Some(b.len()) { return Ok(Err(0)); }
    if sa.len() != 2 || sb.len() != 2 { return Ok(Err(2)); }
    if sa[1] != sb[0] { return Ok(Err(3)); }
    let (m, k, n) = (sa[0] as usize, sa[1] as usize, sb[1] as usize);
    let out_len = m.checked_mul(n).ok_or(Fault::Memory)?;
    let mut out = vec![0.0f32; out_len];
    for i in 0..m {
        for p in 0..k {
            let av = a[i * k + p];
            for j in 0..n {
                out[i * n + j] += av * b[p * n + j];
            }
        }
    }
    for v in &mut out { if v.is_nan() { *v = f32::NAN; } }
    Ok(Ok((Rc::new(vec![sa[0], sb[1]]), Rc::new(out))))
}

fn batch_matmul_f32(sa: &[u64], a: &[f32], sb: &[u64], b: &[f32]) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<f32>>), u32>, Fault> {
    if shape_numel(sa) != Some(a.len()) || shape_numel(sb) != Some(b.len()) { return Ok(Err(0)); }
    if sa.len() != 3 || sb.len() != 3 { return Ok(Err(2)); }
    if sa[0] != sb[0] || sa[2] != sb[1] { return Ok(Err(3)); }
    let (batch, m, k, n) = (sa[0] as usize, sa[1] as usize, sa[2] as usize, sb[2] as usize);
    let out_len = batch.checked_mul(m).and_then(|x| x.checked_mul(n)).ok_or(Fault::Memory)?;
    let mut out = vec![0.0f32; out_len];
    for bi in 0..batch {
        let a_base = bi * m * k;
        let b_base = bi * k * n;
        let o_base = bi * m * n;
        for i in 0..m {
            for p in 0..k {
                let av = a[a_base + i * k + p];
                for j in 0..n {
                    out[o_base + i * n + j] += av * b[b_base + p * n + j];
                }
            }
        }
    }
    for v in &mut out { if v.is_nan() { *v = f32::NAN; } }
    Ok(Ok((Rc::new(vec![sa[0], sa[1], sb[2]]), Rc::new(out))))
}

fn outer_f32(sa: &[u64], a: &[f32], sb: &[u64], b: &[f32]) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<f32>>), u32>, Fault> {
    if shape_numel(sa) != Some(a.len()) || shape_numel(sb) != Some(b.len()) { return Ok(Err(0)); }
    if sa.len() != 1 || sb.len() != 1 { return Ok(Err(2)); }
    let (m, n) = (sa[0] as usize, sb[0] as usize);
    let out_len = m.checked_mul(n).ok_or(Fault::Memory)?;
    let mut out = vec![0.0f32; out_len];
    for i in 0..m {
        for j in 0..n {
            let v = a[i] * b[j];
            out[i * n + j] = if v.is_nan() { f32::NAN } else { v };
        }
    }
    Ok(Ok((Rc::new(vec![sa[0], sb[0]]), Rc::new(out))))
}

fn trace_f32(sa: &[u64], a: &[f32]) -> Result<Result<f32, u32>, Fault> {
    if shape_numel(sa) != Some(a.len()) { return Ok(Err(0)); }
    if sa.len() != 2 || sa[0] != sa[1] { return Ok(Err(2)); }
    let n = sa[0] as usize;
    let mut sum = 0.0f32;
    for i in 0..n {
        sum += a[i * n + i];
    }
    Ok(Ok(if sum.is_nan() { f32::NAN } else { sum }))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("tensor_f32(")
        || body.contains("reshape_f32(")
        || body.contains("matmul_f32(")
        || body.contains("batch_matmul_f32(")
        || body.contains("outer_f32(")
        || body.contains("trace_f32(")
    {
        rt.push_str(RUNTIME_TENSOR);
    }
}
