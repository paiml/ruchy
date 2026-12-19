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

fn mask_validate(
    nrows_u: u64, ncols_u: u64, off: &[u64], cols: &[u64], vals: &[f32],
    moff: &[u64], mcols: &[u64],
) -> Result<(usize, usize), (u32, u64)> {
    let (nr, nc) = csr_validate(nrows_u, ncols_u, off, cols, vals)?;
    if moff.len() != nr + 1 || moff[0] != 0 { return Err((5, 0)); }
    for w in moff.windows(2) {
        if w[1] < w[0] || w[1] > u32::MAX as u64 { return Err((5, 0)); }
    }
    if mcols.len() != moff[nr] as usize { return Err((5, 0)); }
    for r in 0..nr {
        let ms = moff[r] as usize;
        let me = moff[r + 1] as usize;
        let mut prev: Option<u64> = None;
        for &c in &mcols[ms..me] {
            if c >= ncols_u { return Err((5, 0)); }
            if let Some(p) = prev { if c <= p { return Err((5, 0)); } }
            prev = Some(c);
        }
        // Check disjointness with data columns in row r
        let ds = off[r] as usize;
        let de = off[r + 1] as usize;
        let (mut di, mut mi) = (ds, ms);
        while di < de && mi < me {
            if cols[di] == mcols[mi] { return Err((5, 0)); }
            if cols[di] < mcols[mi] { di += 1; } else { mi += 1; }
        }
    }
    Ok((nr, nc))
}

fn masked_f32(nr: u64, nc: u64, off: &[u64], cols: &[u64], vals: &[f32], moff: &[u64], mcols: &[u64]) -> Result<Result<u64, (u32, u64)>, Fault> {
    match mask_validate(nr, nc, off, cols, vals, moff, mcols) {
        Ok(_) => Ok(Ok(mcols.len() as u64)),
        Err(e) => Ok(Err(e)),
    }
}

fn observed_counts_f32(nr: u64, nc: u64, off: &[u64], cols: &[u64], vals: &[f32], moff: &[u64], mcols: &[u64]) -> Result<Result<Rc<Vec<u64>>, (u32, u64)>, Fault> {
    let (nr_u, nc_u) = match mask_validate(nr, nc, off, cols, vals, moff, mcols) {
        Ok(d) => d,
        Err(e) => return Ok(Err(e)),
    };
    let mut obs = vec![nr_u as u64; nc_u];
    for &c in mcols {
        obs[c as usize] -= 1;
    }
    Ok(Ok(Rc::new(obs)))
}

fn filter_columns_f32(
    nr: u64, nc: u64, off: &[u64], cols: &[u64], vals: &[f32],
    moff: &[u64], mcols: &[u64], min_obs: u64,
) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<u64>>, Rc<Vec<u64>>, Rc<Vec<f32>>, Rc<Vec<u64>>, Rc<Vec<u64>>), (u32, u64)>, Fault> {
    let (nr_u, nc_u) = match mask_validate(nr, nc, off, cols, vals, moff, mcols) {
        Ok(d) => d,
        Err(e) => return Ok(Err(e)),
    };
    let mut obs = vec![nr_u as u64; nc_u];
    for &c in mcols { obs[c as usize] -= 1; }
    let mut kept = Vec::new();
    let mut remap = vec![None; nc_u];
    for c in 0..nc_u {
        if obs[c] >= min_obs {
            remap[c] = Some(kept.len() as u64);
            kept.push(c as u64);
        }
    }
    let mut noff = Vec::with_capacity(nr_u + 1);
    let mut ncols = Vec::new();
    let mut nvals = Vec::new();
    noff.push(0u64);
    for r in 0..nr_u {
        for idx in (off[r] as usize)..(off[r + 1] as usize) {
            if let Some(nc_new) = remap[cols[idx] as usize] {
                ncols.push(nc_new);
                let v = vals[idx];
                nvals.push(if v.is_nan() { f32::NAN } else { v });
            }
        }
        noff.push(ncols.len() as u64);
    }
    let mut nmoff = Vec::with_capacity(nr_u + 1);
    let mut nmcols = Vec::new();
    nmoff.push(0u64);
    for r in 0..nr_u {
        for idx in (moff[r] as usize)..(moff[r + 1] as usize) {
            if let Some(nc_new) = remap[mcols[idx] as usize] {
                nmcols.push(nc_new);
            }
        }
        nmoff.push(nmcols.len() as u64);
    }
    Ok(Ok((Rc::new(kept), Rc::new(noff), Rc::new(ncols), Rc::new(nvals), Rc::new(nmoff), Rc::new(nmcols))))
}

fn column_means_f32(nr: u64, nc: u64, off: &[u64], cols: &[u64], vals: &[f32], moff: &[u64], mcols: &[u64]) -> Result<Result<Rc<Vec<f64>>, (u32, u64)>, Fault> {
    let (nr_u, nc_u) = match mask_validate(nr, nc, off, cols, vals, moff, mcols) {
        Ok(d) => d,
        Err(e) => return Ok(Err(e)),
    };
    let mut obs = vec![nr_u as u64; nc_u];
    for &c in mcols { obs[c as usize] -= 1; }
    let mut sums = vec![0.0f64; nc_u];
    for idx in 0..cols.len() {
        sums[cols[idx] as usize] += f64::from(vals[idx]);
    }
    let mut means = Vec::with_capacity(nc_u);
    for c in 0..nc_u {
        if obs[c] == 0 { return Ok(Err((6, c as u64))); }
        let m = sums[c] / (obs[c] as f64);
        means.push(if m.is_nan() { f64::NAN } else { m });
    }
    Ok(Ok(Rc::new(means)))
}

fn sparse_column_means_f32(nr: u64, nc: u64, off: &[u64], cols: &[u64], vals: &[f32]) -> Result<Result<Rc<Vec<f64>>, (u32, u64)>, Fault> {
    let (nr_u, nc_u) = match csr_validate(nr, nc, off, cols, vals) {
        Ok(d) => d,
        Err(e) => return Ok(Err(e)),
    };
    let moff = vec![0u64; nr_u + 1];
    column_means_f32(nr, nc, off, cols, vals, &moff, &[])
}

fn knn_graph_f32(points: &[f32], n_u: u64, d_u: u64, k_u: u64) -> Result<Result<(Rc<Vec<u64>>, Rc<Vec<u64>>, Rc<Vec<f32>>), (u32, u64)>, Fault> {
    if n_u == 0 { return Ok(Err((0, 0))); }
    if d_u == 0 { return Ok(Err((1, 0))); }
    if k_u == 0 || k_u >= n_u { return Ok(Err((2, 0))); }
    let (n, d, k) = (n_u as usize, d_u as usize, k_u as usize);
    if n.checked_mul(d) != Some(points.len()) { return Ok(Err((3, 0))); }
    for (idx, &v) in points.iter().enumerate() {
        if !v.is_finite() { return Ok(Err((4, idx as u64))); }
    }
    if n_u.checked_mul(k_u).map_or(true, |e| e > u32::MAX as u64) { return Ok(Err((6, 0))); }
    let mut off = Vec::with_capacity(n + 1);
    let mut cols = Vec::with_capacity(n * k);
    let mut dists = Vec::with_capacity(n * k);
    off.push(0u64);
    for i in 0..n {
        let mut neigh = Vec::with_capacity(n - 1);
        for j in 0..n {
            if i == j { continue; }
            let mut sq = 0.0f32;
            for dim in 0..d {
                let diff = points[i * d + dim] - points[j * d + dim];
                sq += diff * diff;
            }
            if !sq.is_finite() { return Ok(Err((5, i as u64))); }
            neigh.push((sq, j));
        }
        neigh.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        neigh.truncate(k);
        neigh.sort_by_key(|&(_, j)| j);
        for (dist, j) in neigh {
            cols.push(j as u64);
            dists.push(dist);
        }
        off.push(cols.len() as u64);
    }
    Ok(Ok((Rc::new(off), Rc::new(cols), Rc::new(dists))))
}
"##;

pub(crate) fn append_needed(body: &str, rt: &mut String) {
    if body.contains("csr_f32(")
        || body.contains("sparse_identity_f32(")
        || body.contains("sparse_dense_f32(")
        || body.contains("spmm_f32(")
        || body.contains("spgemm_f32(")
        || body.contains("masked_f32(")
        || body.contains("observed_counts_f32(")
        || body.contains("filter_columns_f32(")
        || body.contains("column_means_f32(")
        || body.contains("sparse_column_means_f32(")
        || body.contains("knn_graph_f32(")
    {
        rt.push_str(RUNTIME_SPARSE);
    }
}
