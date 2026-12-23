// The sparse matrices of aprender-sparse 0.82.0 (see `../kernels.rs`).

/// The offsets, the columns and the values of a sparse matrix as a program
/// holds them.
type Sparse = (Rc<Vec<u64>>, Rc<Vec<u64>>, Floats);

/// Whether the crate can count with each of `xs`: it does so in `u32`.
fn narrow(xs: &[u64]) -> bool {
    xs.iter().all(|x| *x < 1 << 32)
}

/// Whether `off` splits `len` entries into `rows` rows.
fn splits(off: &[u64], rows: u64, len: usize) -> bool {
    off.len() as u64 == rows + 1
        && off[0] == 0
        && off.windows(2).all(|w| w[0] <= w[1])
        && off[off.len() - 1] == len as u64
}

/// The entries of row `i`.
fn entries(off: &[u64], i: usize) -> std::ops::Range<usize> {
    off[i] as usize..off[i + 1] as usize
}

/// Whether the columns of each row ascend and stay below `cols`.
fn ascends(off: &[u64], col: &[u64], cols: u64) -> bool {
    col.iter().all(|c| *c < cols)
        && (1..off.len()).all(|i| col[entries(off, i - 1)].windows(2).all(|c| c[0] < c[1]))
}

/// What is wrong with a sparse matrix.
fn csr_fault(rows: u64, cols: u64, off: &[u64], col: &[u64], val: &[f32]) -> Option<(u32, u64)> {
    if !narrow(&[rows, cols]) || !narrow(off) || !narrow(col) {
        return Some((4, 0));
    }
    if !splits(off, rows, col.len()) {
        return Some((0, 0));
    }
    if col.len() != val.len() {
        return Some((2, 0));
    }
    (!ascends(off, col, cols)).then_some((1, 0))
}

/// What is wrong with a sparse matrix, or with a mask of the cells that
/// have no value: no cell may be in both.
fn mask_fault(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
    moff: &[u64],
    mcol: &[u64],
) -> Option<(u32, u64)> {
    let fault = csr_fault(rows, cols, off, col, val);
    if fault.is_some() {
        return fault;
    }
    if !narrow(moff) || !narrow(mcol) {
        return Some((4, 0));
    }
    let apart = |i: usize| {
        let masked = &mcol[entries(moff, i)];
        col[entries(off, i)]
            .iter()
            .all(|c| masked.binary_search(c).is_err())
    };
    let sound = splits(moff, rows, mcol.len()) && ascends(moff, mcol, cols);
    (!sound || !(0..rows as usize).all(apart)).then_some((5, 0))
}

/// How many entries a sparse matrix has.
fn csr_f32(rows: u64, cols: u64, off: &[u64], col: &[u64], val: &[f32]) -> Given<u64> {
    Ok(match csr_fault(rows, cols, off, col, val) {
        Some(e) => Err(e),
        None => Ok(col.len() as u64),
    })
}

/// The matrix of `n` rows with ones on its diagonal.
fn sparse_identity_f32(n: u64) -> Given<Sparse> {
    if !narrow(&[n]) {
        return Ok(Err((4, 0)));
    }
    let (mut off, mut col) = (room(n as usize + 1)?, room(n as usize)?);
    off.extend(0..=n);
    col.extend(0..n);
    Ok(Ok((
        Rc::new(off),
        Rc::new(col),
        Rc::new(blank(n as usize, 1.0f32)?),
    )))
}

/// Every cell of a sparse matrix.
fn sparse_dense_f32(rows: u64, cols: u64, off: &[u64], col: &[u64], val: &[f32]) -> Given<Floats> {
    if let Some(e) = csr_fault(rows, cols, off, col, val) {
        return Ok(Err(e));
    }
    let (rows, cols) = (rows as usize, cols as usize);
    let mut out = blank(rows.saturating_mul(cols), 0.0f32)?;
    for i in 0..rows {
        for k in entries(off, i) {
            out[i * cols + col[k] as usize] += val[k];
        }
    }
    Ok(Ok(Rc::new(out)))
}

/// The product of a sparse matrix and a dense one with `width` columns.
fn spmm_f32(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
    b: &[f32],
    width: u64,
) -> Given<Floats> {
    if let Some(e) = csr_fault(rows, cols, off, col, val) {
        return Ok(Err(e));
    }
    if !narrow(&[width]) || cols * width != b.len() as u64 {
        return Ok(Err((3, 0)));
    }
    let (rows, width) = (rows as usize, width as usize);
    let mut out = blank(rows.saturating_mul(width), 0.0f32)?;
    // Without entries there is nothing to add, however wide the rows are.
    for i in 0..if val.is_empty() { 0 } else { rows } {
        let to = &mut out[i * width..][..width];
        for k in entries(off, i) {
            let from = &b[col[k] as usize * width..][..width];
            for (o, y) in to.iter_mut().zip(from) {
                *o += val[k] * y;
            }
        }
    }
    Ok(Ok(Rc::new(out)))
}

/// The product of two sparse matrices. A cell that comes to 0 is left out.
fn spgemm_f32(
    ar: u64,
    ac: u64,
    aoff: &[u64],
    acol: &[u64],
    aval: &[f32],
    br: u64,
    bc: u64,
    boff: &[u64],
    bcol: &[u64],
    bval: &[f32],
) -> Given<Sparse> {
    if let Some(e) =
        csr_fault(ar, ac, aoff, acol, aval).or_else(|| csr_fault(br, bc, boff, bcol, bval))
    {
        return Ok(Err(e));
    }
    if ac != br {
        return Ok(Err((3, 0)));
    }
    let (mut row, mut used) = (blank(bc as usize, 0.0f32)?, blank(bc as usize, false)?);
    let (mut off, mut col, mut val) = (room(aoff.len())?, Vec::new(), Vec::new());
    let mut found: Vec<u64> = Vec::new();
    off.push(0u64);
    for i in 0..ar as usize {
        for k in entries(aoff, i) {
            for l in entries(boff, acol[k] as usize) {
                let c = bcol[l] as usize;
                if !std::mem::replace(&mut used[c], true) {
                    found.push(c as u64);
                }
                row[c] += aval[k] * bval[l];
            }
        }
        found.sort_unstable();
        for c in found.drain(..) {
            used[c as usize] = false;
            let x = std::mem::take(&mut row[c as usize]);
            if x != 0.0 {
                col.push(c);
                val.push(x);
            }
        }
        off.push(col.len() as u64);
    }
    Ok(Ok((Rc::new(off), Rc::new(col), Rc::new(val))))
}

/// How many cells a mask has.
fn masked_f32(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
    moff: &[u64],
    mcol: &[u64],
) -> Given<u64> {
    Ok(match mask_fault(rows, cols, off, col, val, moff, mcol) {
        Some(e) => Err(e),
        None => Ok(mcol.len() as u64),
    })
}

/// For each column how many of its cells are not in the mask.
fn observed(rows: u64, cols: u64, mcol: &[u64]) -> Result<Vec<u64>, Fault> {
    let mut out = blank(cols as usize, rows)?;
    for c in mcol {
        out[*c as usize] -= 1;
    }
    Ok(out)
}

/// For each column how many of its cells have a value, be it 0.
fn observed_counts_f32(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
    moff: &[u64],
    mcol: &[u64],
) -> Given<Rc<Vec<u64>>> {
    if let Some(e) = mask_fault(rows, cols, off, col, val, moff, mcol) {
        return Ok(Err(e));
    }
    Ok(Ok(Rc::new(observed(rows, cols, mcol)?)))
}

/// The entries whose column stays, `new` being its number then or
/// `u64::MAX`: the offsets, the columns, and which entries they were.
fn keep(off: &[u64], col: &[u64], new: &[u64]) -> Result<[Vec<u64>; 3], Fault> {
    let mut kept = [room(off.len())?, room(col.len())?, room(col.len())?];
    kept[0].push(0);
    for i in 1..off.len() {
        for k in entries(off, i - 1) {
            let c = new[col[k] as usize];
            if c != u64::MAX {
                kept[1].push(c);
                kept[2].push(k as u64);
            }
        }
        let end = kept[1].len() as u64;
        kept[0].push(end);
    }
    Ok(kept)
}

/// A matrix and its mask without the columns that have fewer than `min`
/// values, after the numbers those columns had.
fn filter_columns_f32(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
    moff: &[u64],
    mcol: &[u64],
    min: u64,
) -> Given<(
    Rc<Vec<u64>>,
    Rc<Vec<u64>>,
    Rc<Vec<u64>>,
    Floats,
    Rc<Vec<u64>>,
    Rc<Vec<u64>>,
)> {
    if let Some(e) = mask_fault(rows, cols, off, col, val, moff, mcol) {
        return Ok(Err(e));
    }
    let mut new = observed(rows, cols, mcol)?;
    let mut old = room(new.len())?;
    for (c, n) in new.iter_mut().enumerate() {
        let stays = *n >= min;
        *n = if stays { old.len() as u64 } else { u64::MAX };
        if stays {
            old.push(c as u64);
        }
    }
    let [o, c, which] = keep(off, col, &new)?;
    let [mo, mc, _] = keep(moff, mcol, &new)?;
    let mut v = room(which.len())?;
    v.extend(which.iter().map(|k| val[*k as usize]));
    Ok(Ok((
        Rc::new(old),
        Rc::new(o),
        Rc::new(c),
        Rc::new(v),
        Rc::new(mo),
        Rc::new(mc),
    )))
}

/// The mean of each column over the cells that are not in the mask.
fn means(rows: u64, cols: u64, col: &[u64], val: &[f32], mcol: &[u64]) -> Given<Rc<Vec<f64>>> {
    let counts = observed(rows, cols, mcol)?;
    if let Some(c) = counts.iter().position(|n| *n == 0) {
        return Ok(Err((6, c as u64)));
    }
    let mut out = blank(counts.len(), 0.0f64)?;
    for (c, x) in col.iter().zip(val) {
        out[*c as usize] += f64::from(*x);
    }
    for (x, n) in out.iter_mut().zip(&counts) {
        *x /= *n as f64;
    }
    Ok(Ok(Rc::new(out)))
}

/// The mean of each column over the cells that are not in the mask.
fn column_means_f32(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
    moff: &[u64],
    mcol: &[u64],
) -> Given<Rc<Vec<f64>>> {
    match mask_fault(rows, cols, off, col, val, moff, mcol) {
        Some(e) => Ok(Err(e)),
        None => means(rows, cols, col, val, mcol),
    }
}

/// The mean of each column.
fn sparse_column_means_f32(
    rows: u64,
    cols: u64,
    off: &[u64],
    col: &[u64],
    val: &[f32],
) -> Given<Rc<Vec<f64>>> {
    match csr_fault(rows, cols, off, col, val) {
        Some(e) => Ok(Err(e)),
        None => means(rows, cols, col, val, &[]),
    }
}

/// Why there is no graph of the `k` nearest of `n` points.
fn knn_fault(points: &[f32], n: u64, dims: u64, k: u64) -> Option<(u32, u64)> {
    if n == 0 {
        return Some((0, 0));
    }
    if dims == 0 {
        return Some((1, 0));
    }
    if k == 0 || k >= n {
        return Some((2, 0));
    }
    if n.checked_mul(dims) != Some(points.len() as u64) {
        return Some((3, 0));
    }
    if n * k >= 1 << 32 {
        return Some((6, 0));
    }
    let wild = points.iter().position(|x| !x.is_finite())?;
    Some((4, wild as u64))
}

/// The square of the distance of two points.
fn apart_f32(x: &[f32], y: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    for (x, y) in x.iter().zip(y) {
        sum += (x - y) * (x - y);
    }
    sum
}

/// For each of `n` points its `k` nearest others, by number, with the
/// squares of their distances. Of two equally near the first counts.
fn knn_graph_f32(points: &[f32], n: u64, dims: u64, k: u64) -> Given<Sparse> {
    if let Some(e) = knn_fault(points, n, dims, k) {
        return Ok(Err(e));
    }
    let (n, dims, k) = (n as usize, dims as usize, k as usize);
    let (mut off, mut col, mut val) = (room(n + 1)?, room(n * k)?, room(n * k)?);
    let mut near: Vec<(f32, usize)> = room(n)?;
    off.push(0u64);
    for (i, x) in points.chunks_exact(dims).enumerate() {
        near.clear();
        near.extend(points.chunks_exact(dims).map(|y| apart_f32(x, y)).zip(0..n));
        near.swap_remove(i);
        if near.iter().any(|(d, _)| !d.is_finite()) {
            return Ok(Err((5, i as u64)));
        }
        near.select_nth_unstable_by(k - 1, |x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
        near.truncate(k);
        near.sort_unstable_by_key(|(_, j)| *j);
        col.extend(near.iter().map(|(_, j)| *j as u64));
        val.extend(near.iter().map(|(d, _)| *d));
        off.push(col.len() as u64);
    }
    Ok(Ok((Rc::new(off), Rc::new(col), Rc::new(val))))
}
