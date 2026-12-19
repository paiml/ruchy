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

fn einsum_f32(spec: &str, sa: &[u64], a: &[f32], sb: &[u64], b: &[f32]) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<f32>>), u32>, Fault> {
    if shape_numel(sa) != Some(a.len()) || shape_numel(sb) != Some(b.len()) { return Ok(Err(0)); }
    let Some((lhs, rhs)) = spec.split_once("->") else { return Ok(Err(2)); };
    let parts: Vec<&str> = lhs.split(',').collect();
    if parts.len() != 2 { return Ok(Err(2)); }
    let (ia, ib, ic) = (parts[0].as_bytes(), parts[1].as_bytes(), rhs.as_bytes());
    let is_lower = |bs: &[u8]| bs.iter().all(|b| b.is_ascii_lowercase());
    if !is_lower(ia) || !is_lower(ib) || !is_lower(ic) { return Ok(Err(2)); }
    if ia.len() != sa.len() || ib.len() != sb.len() { return Ok(Err(2)); }
    let mut dims = [None::<usize>; 26];
    for (&ch, &d) in ia.iter().zip(sa.iter()) {
        let idx = (ch - b'a') as usize;
        let d = d as usize;
        if let Some(prev) = dims[idx] { if prev != d { return Ok(Err(3)); } } else { dims[idx] = Some(d); }
    }
    for (&ch, &d) in ib.iter().zip(sb.iter()) {
        let idx = (ch - b'a') as usize;
        let d = d as usize;
        if let Some(prev) = dims[idx] { if prev != d { return Ok(Err(3)); } } else { dims[idx] = Some(d); }
    }
    let mut in_out = [false; 26];
    let mut out_shape = Vec::with_capacity(ic.len());
    for &ch in ic {
        let idx = (ch - b'a') as usize;
        if in_out[idx] { return Ok(Err(2)); }
        let Some(d) = dims[idx] else { return Ok(Err(2)); };
        in_out[idx] = true;
        out_shape.push(d as u64);
    }
    let mut contract = Vec::new();
    let mut seen_c = [false; 26];
    for &ch in ia.iter().chain(ib.iter()) {
        let idx = (ch - b'a') as usize;
        if !in_out[idx] && !seen_c[idx] {
            seen_c[idx] = true;
            contract.push(idx);
        }
    }
    let make_strides = |shape: &[u64]| -> Vec<usize> {
        let mut st = vec![1usize; shape.len()];
        for i in (0..shape.len().saturating_sub(1)).rev() {
            st[i] = st[i + 1] * (shape[i + 1] as usize);
        }
        st
    };
    let sa_st = make_strides(sa);
    let sb_st = make_strides(sb);
    let out_len = shape_numel(&out_shape).ok_or(Fault::Memory)?;
    let mut out = vec![0.0f32; out_len];
    let c_total: usize = contract.iter().map(|&idx| dims[idx].unwrap()).product();
    let mut coords = [0usize; 26];
    for o_flat in 0..out_len {
        let mut rem = o_flat;
        for k in (0..ic.len()).rev() {
            let idx = (ic[k] - b'a') as usize;
            let d = dims[idx].unwrap();
            coords[idx] = if d == 0 { 0 } else { rem % d };
            if d > 0 { rem /= d; }
        }
        let mut acc = 0.0f32;
        for c_flat in 0..c_total {
            let mut crem = c_flat;
            for &idx in contract.iter().rev() {
                let d = dims[idx].unwrap();
                coords[idx] = if d == 0 { 0 } else { crem % d };
                if d > 0 { crem /= d; }
            }
            let mut oa = 0usize;
            for (k, &ch) in ia.iter().enumerate() { oa += coords[(ch - b'a') as usize] * sa_st[k]; }
            let mut ob = 0usize;
            for (k, &ch) in ib.iter().enumerate() { ob += coords[(ch - b'a') as usize] * sb_st[k]; }
            acc += a[oa] * b[ob];
        }
        out[o_flat] = if acc.is_nan() { f32::NAN } else { acc };
    }
    Ok(Ok((Rc::new(out_shape), Rc::new(out))))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("tensor_f32(")
        || body.contains("reshape_f32(")
        || body.contains("matmul_f32(")
        || body.contains("batch_matmul_f32(")
        || body.contains("outer_f32(")
        || body.contains("trace_f32(")
        || body.contains("einsum_f32(")
    {
        rt.push_str(RUNTIME_TENSOR);
    }
}
