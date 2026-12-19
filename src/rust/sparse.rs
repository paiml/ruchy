//! Demand-driven standalone Rust helpers for `aprender-sparse` built-ins
//! (`csr`, `sparse_identity`, `sparse_dense`, `spmm`, `spgemm`).
//!
//! Error codes match `type SparseError := | BadOffsets | BadColumns | ValueCount
//! | ProductShape | PastU32 | BadMask | ColumnMissing Nat`:
//! `0=BadOffsets`, `1=BadColumns`, `2=ValueCount`, `3=ProductShape`,
//! `4=PastU32`, `5=BadMask`, `6=ColumnMissing(col)`.

pub(crate) const RUNTIME_SPARSE: &str = r##"
fn csr_validate(nrows_u: u64, ncols_u: u64, offsets: &[u64], cols: &[u64], vals: &[f32]) -> Result<(usize, usize), (u32, u64)> {
    let nrows = usize::try_from(nrows_u).map_err(|_| (4, 0))?;
    let ncols = usize::try_from(ncols_u).map_err(|_| (4, 0))?;
    if nrows_u > u32::MAX as u64 || ncols_u > u32::MAX as u64 { return Err((4, 0)); }
    if offsets.len() != nrows + 1 || offsets[0] != 0 { return Err((0, 0)); }
    for w in offsets.windows(2) {
        if w[1] < w[0] || w[1] > u32::MAX as u64 { return Err((0, 0)); }
    }
    let nnz = offsets[nrows] as usize;
    if cols.len() != nnz { return Err((1, 0)); }
    if vals.len() != nnz { return Err((2, 0)); }
    for r in 0..nrows {
        let s = offsets[r] as usize;
        let e = offsets[r + 1] as usize;
        let mut prev: Option<u64> = None;
        for &c in &cols[s..e] {
            if c >= ncols_u { return Err((1, 0)); }
            if let Some(p) = prev {
                if c <= p { return Err((1, 0)); }
            }
            prev = Some(c);
        }
    }
    Ok((nrows, ncols))
}

fn csr_f32(nrows: u64, ncols: u64, offsets: &[u64], cols: &[u64], vals: &[f32]) -> Result<Result<u64, (u32, u64)>, Fault> {
    match csr_validate(nrows, ncols, offsets, cols, vals) {
        Ok(_) => Ok(Ok(vals.len() as u64)),
        Err(e) => Ok(Err(e)),
    }
}

fn sparse_identity_f32(n_u: u64) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<u64>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if n_u > u32::MAX as u64 { return Ok(Err((4, 0))); }
    let n = usize::try_from(n_u).map_err(|_| Fault::Memory)?;
    let offsets: Vec<u64> = (0..=n as u64).collect();
    let cols: Vec<u64> = (0..n as u64).collect();
    let vals = vec![1.0f32; n];
    Ok(Ok((Rc::new(offsets), Rc::new(cols), Rc::new(vals))))
}

fn sparse_dense_f32(nrows: u64, ncols: u64, offsets: &[u64], cols: &[u64], vals: &[f32]) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let (nr, nc) = match csr_validate(nrows, ncols, offsets, cols, vals) {
        Ok(dims) => dims,
        Err(e) => return Ok(Err(e)),
    };
    let total = nr.checked_mul(nc).ok_or(Fault::Memory)?;
    let mut out = vec![0.0f32; total];
    for r in 0..nr {
        let s = offsets[r] as usize;
        let e = offsets[r + 1] as usize;
        for idx in s..e {
            let v = vals[idx];
            out[r * nc + cols[idx] as usize] = if v.is_nan() { f32::NAN } else { v };
        }
    }
    Ok(Ok(Rc::new(out)))
}

fn spmm_f32(nrows: u64, ncols: u64, offsets: &[u64], cols: &[u64], vals: &[f32], b: &[f32], b_cols_u: u64) -> Result<Result<Rc<Vec<f32>>, (u32, u64)>, Fault> {
    let (nr, nc) = match csr_validate(nrows, ncols, offsets, cols, vals) {
        Ok(dims) => dims,
        Err(e) => return Ok(Err(e)),
    };
    let bc = match usize::try_from(b_cols_u) {
        Ok(v) => v,
        Err(_) => return Ok(Err((3, 0))),
    };
    if nc.checked_mul(bc) != Some(b.len()) { return Ok(Err((3, 0))); }
    let out_len = nr.checked_mul(bc).ok_or(Fault::Memory)?;
    let mut out = vec![0.0f32; out_len];
    for r in 0..nr {
        let s = offsets[r] as usize;
        let e = offsets[r + 1] as usize;
        for idx in s..e {
            let k = cols[idx] as usize;
            let a_val = vals[idx];
            for j in 0..bc {
                out[r * bc + j] += a_val * b[k * bc + j];
            }
        }
    }
    for v in &mut out {
        if v.is_nan() { *v = f32::NAN; }
    }
    Ok(Ok(Rc::new(out)))
}

fn spgemm_f32(
    ar: u64, ac: u64, ao: &[u64], acols: &[u64], avals: &[f32],
    br: u64, bc: u64, bo: &[u64], bcols: &[u64], bvals: &[f32],
) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<u64>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    let (anr, anc) = match csr_validate(ar, ac, ao, acols, avals) {
        Ok(d) => d,
        Err(e) => return Ok(Err(e)),
    };
    let (bnr, bnc) = match csr_validate(br, bc, bo, bcols, bvals) {
        Ok(d) => d,
        Err(e) => return Ok(Err(e)),
    };
    if anc != bnr { return Ok(Err((3, 0))); }
    let mut out_off = Vec::with_capacity(anr + 1);
    let mut out_cols = Vec::new();
    let mut out_vals = Vec::new();
    out_off.push(0u64);
    let mut acc = vec![0.0f32; bnc];
    let mut touched = vec![false; bnc];
    let mut cols_in_row = Vec::new();
    for r in 0..anr {
        cols_in_row.clear();
        let s = ao[r] as usize;
        let e = ao[r + 1] as usize;
        for idx in s..e {
            let k = acols[idx] as usize;
            let av = avals[idx];
            let bs = bo[k] as usize;
            let be = bo[k + 1] as usize;
            for bidx in bs..be {
                let c = bcols[bidx] as usize;
                if !touched[c] {
                    touched[c] = true;
                    cols_in_row.push(c);
                }
                acc[c] += av * bvals[bidx];
            }
        }
        cols_in_row.sort_unstable();
        for &c in &cols_in_row {
            let v = acc[c];
            acc[c] = 0.0;
            touched[c] = false;
            if v != 0.0 || v.is_nan() {
                out_cols.push(c as u64);
                out_vals.push(if v.is_nan() { f32::NAN } else { v });
            }
        }
        out_off.push(out_cols.len() as u64);
    }
    Ok(Ok((Rc::new(out_off), Rc::new(out_cols), Rc::new(out_vals))))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("csr_f32(")
        || body.contains("sparse_identity_f32(")
        || body.contains("sparse_dense_f32(")
        || body.contains("spmm_f32(")
        || body.contains("spgemm_f32(")
    {
        rt.push_str(RUNTIME_SPARSE);
    }
}
