//! Bit-exact reference evaluator matching the exact lane-blocked, tree, and
//! pairwise reduction schedules emitted for CPU Rust and PTX builder Rust.

use crate::spec::{FmaPolicy, KernelKind, KernelSpec, SpecError, SumOrder};

#[inline]
fn step(acc: f32, a: f32, b: f32, fma: FmaPolicy) -> f32 {
    match fma {
        FmaPolicy::Fused => a.mul_add(b, acc),
        FmaPolicy::Separate => acc + (a * b),
    }
}

/// Tree-reduce a power-of-two slice of length 1, 4, 8, or 16.
fn reduce_tree(vals: &[f32]) -> f32 {
    match vals.len() {
        1 => vals[0],
        2 => vals[0] + vals[1],
        4 => (vals[0] + vals[1]) + (vals[2] + vals[3]),
        8 => {
            ((vals[0] + vals[1]) + (vals[2] + vals[3]))
                + ((vals[4] + vals[5]) + (vals[6] + vals[7]))
        }
        16 => {
            let lo = ((vals[0] + vals[1]) + (vals[2] + vals[3]))
                + ((vals[4] + vals[5]) + (vals[6] + vals[7]));
            let hi = ((vals[8] + vals[9]) + (vals[10] + vals[11]))
                + ((vals[12] + vals[13]) + (vals[14] + vals[15]));
            lo + hi
        }
        _ => vals.iter().copied().fold(0.0f32, |a, b| a + b),
    }
}

fn reduce_lanes(acc: &[f32], lanes: usize, order: SumOrder) -> f32 {
    match order {
        SumOrder::LaneBlocked => {
            let mut s = acc[0];
            for &v in &acc[1..lanes] {
                s += v;
            }
            s
        }
        SumOrder::Tree => reduce_tree(&acc[..lanes]),
        SumOrder::Pairwise => unreachable!(),
    }
}

fn dot_blocked(
    a: &[f32],
    b: &[f32],
    lanes: usize,
    unroll: usize,
    order: SumOrder,
    fma: FmaPolicy,
) -> f32 {
    let n = a.len();
    let stride = lanes * unroll;
    let mut i = 0usize;
    let mut acc = [0.0f32; 16];
    while i + stride <= n {
        for u in 0..unroll {
            let base = i + u * lanes;
            for lane in 0..lanes {
                acc[lane] = step(acc[lane], a[base + lane], b[base + lane], fma);
            }
        }
        i += stride;
    }
    while i + lanes <= n {
        for lane in 0..lanes {
            acc[lane] = step(acc[lane], a[i + lane], b[i + lane], fma);
        }
        i += lanes;
    }
    let mut sum = reduce_lanes(&acc, lanes, order);
    while i < n {
        sum = step(sum, a[i], b[i], fma);
        i += 1;
    }
    sum
}

fn dot_pairwise(a: &[f32], b: &[f32], lanes: usize, unroll: usize, fma: FmaPolicy) -> f32 {
    let n = a.len();
    let stride = lanes * unroll;
    let mut i = 0usize;
    let mut sum = 0.0f32;
    let mut chunk = [0.0f32; 16];
    while i + stride <= n {
        for u in 0..unroll {
            let base = i + u * lanes;
            for lane in 0..lanes {
                chunk[lane] = step(0.0f32, a[base + lane], b[base + lane], fma);
            }
            sum += reduce_tree(&chunk[..lanes]);
        }
        i += stride;
    }
    while i + lanes <= n {
        for lane in 0..lanes {
            chunk[lane] = step(0.0f32, a[i + lane], b[i + lane], fma);
        }
        sum += reduce_tree(&chunk[..lanes]);
        i += lanes;
    }
    while i < n {
        sum = step(sum, a[i], b[i], fma);
        i += 1;
    }
    sum
}

/// Evaluate a 1D `f32` dot product with explicit lane count, unroll factor,
/// summation order, and FMA policy.
fn dot_schedule(
    a: &[f32],
    b: &[f32],
    lanes: usize,
    unroll: usize,
    order: SumOrder,
    fma: FmaPolicy,
) -> f32 {
    match order {
        SumOrder::LaneBlocked | SumOrder::Tree => dot_blocked(a, b, lanes, unroll, order, fma),
        SumOrder::Pairwise => dot_pairwise(a, b, lanes, unroll, fma),
    }
}

/// Bit-exact reference evaluator for [`KernelKind::DotF32`].
pub fn eval_dot(spec: &KernelSpec, a: &[f32], b: &[f32]) -> Result<f32, SpecError> {
    spec.validate()?;
    if !matches!(spec.kind, KernelKind::DotF32) {
        return Err(SpecError::DimensionMismatch(format!(
            "eval_dot requires DotF32, got {}",
            spec.kind.tag()
        )));
    }
    if a.len() != b.len() {
        return Err(SpecError::DimensionMismatch(format!(
            "dot inputs differ in length: {} vs {}",
            a.len(),
            b.len()
        )));
    }
    Ok(dot_schedule(
        a,
        b,
        spec.lanes as usize,
        spec.unroll as usize,
        spec.sum_order,
        spec.fma,
    ))
}

/// Bit-exact reference evaluator for [`KernelKind::MatVecF32`].
pub fn eval_matvec(
    spec: &KernelSpec,
    a: &[f32],
    x: &[f32],
    rows: usize,
    cols: usize,
) -> Result<Vec<f32>, SpecError> {
    spec.validate()?;
    if !matches!(spec.kind, KernelKind::MatVecF32) {
        return Err(SpecError::DimensionMismatch(format!(
            "eval_matvec requires MatVecF32, got {}",
            spec.kind.tag()
        )));
    }
    let expected_a = rows
        .checked_mul(cols)
        .ok_or_else(|| SpecError::DimensionMismatch("rows * cols overflow".to_string()))?;
    if a.len() != expected_a {
        return Err(SpecError::DimensionMismatch(format!(
            "matrix length {} != rows*cols ({expected_a})",
            a.len()
        )));
    }
    if x.len() != cols {
        return Err(SpecError::DimensionMismatch(format!(
            "vector length {} != cols ({cols})",
            x.len()
        )));
    }
    let mut out = Vec::new();
    out.try_reserve_exact(rows).map_err(|_| {
        SpecError::DimensionMismatch(format!("matvec output length {rows} exceeds capacity"))
    })?;
    for r in 0..rows {
        let row = &a[r * cols..(r + 1) * cols];
        out.push(dot_schedule(
            row,
            x,
            spec.lanes as usize,
            spec.unroll as usize,
            spec.sum_order,
            spec.fma,
        ));
    }
    Ok(out)
}

fn eval_tile_k_blocked(
    spec: &KernelSpec,
    a_row: &[f32],
    b: &[f32],
    n: usize,
    col: usize,
    k_range: (usize, usize),
) -> f32 {
    let lanes = spec.lanes as usize;
    let unroll = spec.unroll as usize;
    let stride = lanes * unroll;
    let (mut p, k_end) = k_range;
    let mut acc = [0.0f32; 16];
    while k_end - p >= stride {
        for u in 0..unroll {
            let base = p + u * lanes;
            for lane in 0..lanes {
                acc[lane] = step(
                    acc[lane],
                    a_row[base + lane],
                    b[(base + lane) * n + col],
                    spec.fma,
                );
            }
        }
        p += stride;
    }
    while k_end - p >= lanes {
        for lane in 0..lanes {
            acc[lane] = step(
                acc[lane],
                a_row[p + lane],
                b[(p + lane) * n + col],
                spec.fma,
            );
        }
        p += lanes;
    }
    let mut tile_sum = reduce_lanes(&acc, lanes, spec.sum_order);
    while p < k_end {
        tile_sum = step(tile_sum, a_row[p], b[p * n + col], spec.fma);
        p += 1;
    }
    tile_sum
}

fn eval_tile_k_pairwise(
    spec: &KernelSpec,
    a_row: &[f32],
    b: &[f32],
    n: usize,
    col: usize,
    k_range: (usize, usize),
) -> f32 {
    let lanes = spec.lanes as usize;
    let unroll = spec.unroll as usize;
    let stride = lanes * unroll;
    let (mut p, k_end) = k_range;
    let mut tile_sum = 0.0f32;
    let mut chunk = [0.0f32; 16];
    while k_end - p >= stride {
        for u in 0..unroll {
            let base = p + u * lanes;
            for lane in 0..lanes {
                chunk[lane] = step(
                    0.0f32,
                    a_row[base + lane],
                    b[(base + lane) * n + col],
                    spec.fma,
                );
            }
            tile_sum += reduce_tree(&chunk[..lanes]);
        }
        p += stride;
    }
    while k_end - p >= lanes {
        for lane in 0..lanes {
            chunk[lane] = step(0.0f32, a_row[p + lane], b[(p + lane) * n + col], spec.fma);
        }
        tile_sum += reduce_tree(&chunk[..lanes]);
        p += lanes;
    }
    while p < k_end {
        tile_sum = step(tile_sum, a_row[p], b[p * n + col], spec.fma);
        p += 1;
    }
    tile_sum
}

fn eval_matmul_elem(
    spec: &KernelSpec,
    a_row: &[f32],
    b: &[f32],
    n: usize,
    k: usize,
    col: usize,
    tk: usize,
) -> f32 {
    let mut total = 0.0f32;
    let mut k0 = 0usize;
    while k0 < k {
        let k_end = k0.saturating_add(tk).min(k);
        let tile_sum = match spec.sum_order {
            SumOrder::LaneBlocked | SumOrder::Tree => {
                eval_tile_k_blocked(spec, a_row, b, n, col, (k0, k_end))
            }
            SumOrder::Pairwise => eval_tile_k_pairwise(spec, a_row, b, n, col, (k0, k_end)),
        };
        total += tile_sum;
        k0 = k_end;
    }
    total
}

/// Bit-exact reference evaluator for [`KernelKind::MatMulTileF32`].
///
/// Computes `C[m x n] = A[m x k] * B[k x n]` in row-major order, iterating in
/// `(tile_m, tile_n, tile_k)` tiles with the exact lane/unroll/sum-order/FMA
/// schedule for each output element `(row, col)`.
pub fn eval_matmul_tile(
    spec: &KernelSpec,
    a: &[f32],
    b: &[f32],
    m: usize,
    n: usize,
    k: usize,
) -> Result<Vec<f32>, SpecError> {
    spec.validate()?;
    let KernelKind::MatMulTileF32 {
        tile_m,
        tile_n,
        tile_k,
    } = spec.kind
    else {
        return Err(SpecError::DimensionMismatch(format!(
            "eval_matmul_tile requires MatMulTileF32, got {}",
            spec.kind.tag()
        )));
    };
    let expected_a = m
        .checked_mul(k)
        .ok_or_else(|| SpecError::DimensionMismatch("m * k overflow".to_string()))?;
    let expected_b = k
        .checked_mul(n)
        .ok_or_else(|| SpecError::DimensionMismatch("k * n overflow".to_string()))?;
    let expected_c = m
        .checked_mul(n)
        .ok_or_else(|| SpecError::DimensionMismatch("m * n overflow".to_string()))?;
    if a.len() != expected_a {
        return Err(SpecError::DimensionMismatch(format!(
            "matrix A length {} != m*k ({expected_a})",
            a.len()
        )));
    }
    if b.len() != expected_b {
        return Err(SpecError::DimensionMismatch(format!(
            "matrix B length {} != k*n ({expected_b})",
            b.len()
        )));
    }
    let (tm, tn, tk) = (tile_m as usize, tile_n as usize, tile_k as usize);
    if m == 0 || n == 0 {
        return Ok(Vec::new());
    }
    let mut c = Vec::new();
    c.try_reserve_exact(expected_c).map_err(|_| {
        SpecError::DimensionMismatch(format!(
            "matmul output length {expected_c} exceeds capacity"
        ))
    })?;
    c.resize(expected_c, 0.0f32);

    let mut r0 = 0usize;
    while r0 < m {
        let r_end = r0.saturating_add(tm).min(m);
        let mut c0 = 0usize;
        while c0 < n {
            let c_end = c0.saturating_add(tn).min(n);
            for row in r0..r_end {
                let a_row = &a[row * k..(row + 1) * k];
                for col in c0..c_end {
                    c[row * n + col] = eval_matmul_elem(spec, a_row, b, n, k, col, tk);
                }
            }
            c0 = c_end;
        }
        r0 = r_end;
    }

    Ok(c)
}
