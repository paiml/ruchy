//! Optimized safe-Rust candidate implementations for the seven prioritized
//! `aprender` hot-kernel targets.
//!
//! Candidate kernels apply:
//! - an explicit short-slice (`<= SHORT_SLICE_THRESHOLD`) fast path for all six
//!   variable-length kernels (`dot`, `argmax`, `cosine`, `axpy`, `softmax`,
//!   `rmsnorm`), while `q4k_dot` operates on 32-element quantized blocks,
//! - 4x unrolled accumulators for larger slices,
//! - safe-fallback FMA gating via [`fma_safe`], and
//! - whole-slice pre-validation before mutating any `&mut [f32]` output.

use crate::reference::{Q4K_BLOCK_SIZE, Q4K_BYTES_PER_BLOCK};
use crate::KernelError;

/// Maximum slice length routed to the low-overhead scalar short-slice path.
pub const SHORT_SLICE_THRESHOLD: usize = 31;

/// Safe-fallback multiply-add helper (`a * b + c`).
///
/// Uses hardware `f32::mul_add` only when the target enables hardware FMA
/// (`fma` on x86/x86_64 or `neon` on arm64), avoiding scalar `libm::fmaf` calls
/// on fallback targets.
#[inline(always)]
pub fn fma_safe(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(any(
        target_feature = "fma",
        all(target_arch = "aarch64", target_feature = "neon")
    ))]
    {
        a.mul_add(b, c)
    }
    #[cfg(not(any(
        target_feature = "fma",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        a * b + c
    }
}

#[inline(always)]
fn fma_safe_f64(a: f64, b: f64, c: f64) -> f64 {
    #[cfg(any(
        target_feature = "fma",
        all(target_arch = "aarch64", target_feature = "neon")
    ))]
    {
        a.mul_add(b, c)
    }
    #[cfg(not(any(
        target_feature = "fma",
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        a * b + c
    }
}

/// Optimized candidate dot product with short-slice dispatch and 4x unrolling.
///
/// # Errors
///
/// Returns [`KernelError::LengthMismatch`] when `a.len() != b.len()`.
pub fn dot(a: &[f32], b: &[f32]) -> Result<f32, KernelError> {
    if a.len() != b.len() {
        return Err(KernelError::LengthMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }
    if a.len() <= SHORT_SLICE_THRESHOLD {
        return Ok(dot_short(a, b));
    }
    Ok(dot_unrolled(a, b))
}

#[inline]
fn dot_short(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = 0.0_f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        acc = fma_safe(x, y, acc);
    }
    acc
}

#[inline]
fn dot_unrolled(a: &[f32], b: &[f32]) -> f32 {
    let (mut acc0, mut acc1, mut acc2, mut acc3) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    let (a_chunks, a_rem) = a.as_chunks::<4>();
    let (b_chunks, b_rem) = b.as_chunks::<4>();

    for (ac, bc) in a_chunks.iter().zip(b_chunks.iter()) {
        acc0 = fma_safe(ac[0], bc[0], acc0);
        acc1 = fma_safe(ac[1], bc[1], acc1);
        acc2 = fma_safe(ac[2], bc[2], acc2);
        acc3 = fma_safe(ac[3], bc[3], acc3);
    }

    let tail = dot_short(a_rem, b_rem);
    ((acc0 + acc1) + (acc2 + acc3)) + tail
}

/// Optimized candidate argmax with short-slice dispatch and 4x unrolling.
///
/// Preserves exact first-`NaN` error reporting and earliest-index tie-breaking.
///
/// # Errors
///
/// Returns [`KernelError::NonFiniteInput`] with the index of the first `NaN`.
pub fn argmax(x: &[f32]) -> Result<Option<usize>, KernelError> {
    let Some(&first) = x.first() else {
        return Ok(None);
    };
    if first.is_nan() {
        return Err(KernelError::NonFiniteInput { index: 0 });
    }
    if x.len() <= SHORT_SLICE_THRESHOLD {
        return argmax_short(x, first).map(Some);
    }
    argmax_unrolled(x, first).map(Some)
}

#[inline]
fn argmax_short(x: &[f32], init_val: f32) -> Result<usize, KernelError> {
    let mut best_idx = 0usize;
    let mut best_val = init_val;
    for (i, &v) in x.iter().enumerate().skip(1) {
        if v.is_nan() {
            return Err(KernelError::NonFiniteInput { index: i });
        }
        if v > best_val {
            best_val = v;
            best_idx = i;
        }
    }
    Ok(best_idx)
}

#[inline]
fn update_best_chunk(
    chunk: &[f32; 4],
    base: usize,
    best_val: &mut f32,
    best_idx: &mut usize,
) -> Result<(), KernelError> {
    for (lane, &v) in chunk.iter().enumerate() {
        if v.is_nan() {
            return Err(KernelError::NonFiniteInput { index: base + lane });
        }
        if v > *best_val {
            *best_val = v;
            *best_idx = base + lane;
        }
    }
    Ok(())
}

#[inline]
fn argmax_unrolled(x: &[f32], first: f32) -> Result<usize, KernelError> {
    let mut best_idx = 0usize;
    let mut best_val = first;
    let (chunks, rem) = x.as_chunks::<4>();

    for (chunk_idx, c) in chunks.iter().enumerate() {
        update_best_chunk(c, chunk_idx * 4, &mut best_val, &mut best_idx)?;
    }

    let base = chunks.len() * 4;
    for (offset, &v) in rem.iter().enumerate() {
        if v.is_nan() {
            return Err(KernelError::NonFiniteInput {
                index: base + offset,
            });
        }
        if v > best_val {
            best_val = v;
            best_idx = base + offset;
        }
    }
    Ok(best_idx)
}

/// Optimized candidate cosine similarity with short-slice dispatch and 4x
/// unrolled `f64` accumulators.
///
/// # Errors
///
/// Returns [`KernelError::LengthMismatch`] when `a.len() != b.len()`.
pub fn cosine(a: &[f32], b: &[f32]) -> Result<f32, KernelError> {
    if a.len() != b.len() {
        return Err(KernelError::LengthMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }
    let (dot_acc, norm_a, norm_b) = if a.len() <= SHORT_SLICE_THRESHOLD {
        cosine_accum_short(a, b)
    } else {
        cosine_accum_unrolled(a, b)
    };
    Ok(finalize_cosine(dot_acc, norm_a, norm_b))
}

#[inline]
fn finalize_cosine(dot_acc: f64, norm_a: f64, norm_b: f64) -> f32 {
    if dot_acc.is_nan() || norm_a.is_nan() || norm_b.is_nan() {
        return f32::NAN;
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return 0.0;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        0.0
    } else {
        (dot_acc / denom) as f32
    }
}

#[inline]
fn cosine_accum_short(a: &[f32], b: &[f32]) -> (f64, f64, f64) {
    let (mut dot_acc, mut norm_a, mut norm_b) = (0.0_f64, 0.0_f64, 0.0_f64);
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xd = f64::from(x);
        let yd = f64::from(y);
        dot_acc = fma_safe_f64(xd, yd, dot_acc);
        norm_a = fma_safe_f64(xd, xd, norm_a);
        norm_b = fma_safe_f64(yd, yd, norm_b);
    }
    (dot_acc, norm_a, norm_b)
}

#[inline]
fn cosine_accum_unrolled(a: &[f32], b: &[f32]) -> (f64, f64, f64) {
    let (mut d0, mut d1, mut d2, mut d3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut a0, mut a1, mut a2, mut a3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut b0, mut b1, mut b2, mut b3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);

    let (a_chunks, a_rem) = a.as_chunks::<4>();
    let (b_chunks, b_rem) = b.as_chunks::<4>();

    for (ac, bc) in a_chunks.iter().zip(b_chunks.iter()) {
        let (x0, x1, x2, x3) = (
            f64::from(ac[0]),
            f64::from(ac[1]),
            f64::from(ac[2]),
            f64::from(ac[3]),
        );
        let (y0, y1, y2, y3) = (
            f64::from(bc[0]),
            f64::from(bc[1]),
            f64::from(bc[2]),
            f64::from(bc[3]),
        );
        d0 = fma_safe_f64(x0, y0, d0);
        d1 = fma_safe_f64(x1, y1, d1);
        d2 = fma_safe_f64(x2, y2, d2);
        d3 = fma_safe_f64(x3, y3, d3);

        a0 = fma_safe_f64(x0, x0, a0);
        a1 = fma_safe_f64(x1, x1, a1);
        a2 = fma_safe_f64(x2, x2, a2);
        a3 = fma_safe_f64(x3, x3, a3);

        b0 = fma_safe_f64(y0, y0, b0);
        b1 = fma_safe_f64(y1, y1, b1);
        b2 = fma_safe_f64(y2, y2, b2);
        b3 = fma_safe_f64(y3, y3, b3);
    }

    let (td, ta, tb) = cosine_accum_short(a_rem, b_rem);
    (
        ((d0 + d1) + (d2 + d3)) + td,
        ((a0 + a1) + (a2 + a3)) + ta,
        ((b0 + b1) + (b2 + b3)) + tb,
    )
}

/// Optimized candidate in-place `y[i] += alpha * x[i]`.
///
/// Validates lengths before any write so an error leaves `y` untouched.
///
/// # Errors
///
/// Returns [`KernelError::LengthMismatch`] when `x.len() != y.len()`.
pub fn axpy(alpha: f32, x: &[f32], y: &mut [f32]) -> Result<(), KernelError> {
    if x.len() != y.len() {
        return Err(KernelError::LengthMismatch {
            expected: x.len(),
            actual: y.len(),
        });
    }
    if x.len() <= SHORT_SLICE_THRESHOLD {
        axpy_short(alpha, x, y);
        return Ok(());
    }
    let (x_chunks, x_rem) = x.as_chunks::<4>();
    let (y_chunks, y_rem) = y.as_chunks_mut::<4>();
    for (xc, yc) in x_chunks.iter().zip(y_chunks.iter_mut()) {
        yc[0] = fma_safe(alpha, xc[0], yc[0]);
        yc[1] = fma_safe(alpha, xc[1], yc[1]);
        yc[2] = fma_safe(alpha, xc[2], yc[2]);
        yc[3] = fma_safe(alpha, xc[3], yc[3]);
    }
    axpy_short(alpha, x_rem, y_rem);
    Ok(())
}

#[inline]
fn axpy_short(alpha: f32, x: &[f32], y: &mut [f32]) {
    for (yi, &xi) in y.iter_mut().zip(x.iter()) {
        *yi = fma_safe(alpha, xi, *yi);
    }
}

/// Optimized candidate in-place softmax with pre-mutation validation,
/// short-slice dispatch, and 4x unrolled passes.
///
/// # Errors
///
/// - Returns [`KernelError::EmptyInput`] when `x.is_empty()`.
/// - Returns [`KernelError::NonFiniteInput`] with the first non-finite index
///   without mutating `x`.
pub fn softmax(x: &mut [f32]) -> Result<(), KernelError> {
    if x.is_empty() {
        return Err(KernelError::EmptyInput);
    }
    if x.len() <= SHORT_SLICE_THRESHOLD {
        return softmax_short(x);
    }
    let max_val = find_finite_max_unrolled(x)?;
    let sum = exp_sum_unrolled(x, max_val);
    scale_unrolled(x, (1.0_f64 / sum) as f32);
    Ok(())
}

#[inline]
fn softmax_short(x: &mut [f32]) -> Result<(), KernelError> {
    let mut max_val = f32::NEG_INFINITY;
    for (i, &v) in x.iter().enumerate() {
        if !v.is_finite() {
            return Err(KernelError::NonFiniteInput { index: i });
        }
        if v > max_val {
            max_val = v;
        }
    }
    let mut sum = 0.0_f64;
    for v in x.iter_mut() {
        let e = (*v - max_val).exp();
        *v = e;
        sum += f64::from(e);
    }
    let inv_sum = (1.0_f64 / sum) as f32;
    for v in x.iter_mut() {
        *v *= inv_sum;
    }
    Ok(())
}

#[inline]
fn find_finite_max_unrolled(x: &[f32]) -> Result<f32, KernelError> {
    let mut max_val = f32::NEG_INFINITY;
    let (chunks, rem) = x.as_chunks::<4>();
    for (chunk_idx, c) in chunks.iter().enumerate() {
        let base = chunk_idx * 4;
        for (lane, &v) in c.iter().enumerate() {
            if !v.is_finite() {
                return Err(KernelError::NonFiniteInput { index: base + lane });
            }
            if v > max_val {
                max_val = v;
            }
        }
    }
    let base = chunks.len() * 4;
    for (offset, &v) in rem.iter().enumerate() {
        if !v.is_finite() {
            return Err(KernelError::NonFiniteInput {
                index: base + offset,
            });
        }
        if v > max_val {
            max_val = v;
        }
    }
    Ok(max_val)
}

#[inline]
fn exp_sum_unrolled(x: &mut [f32], max_val: f32) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut_chunks, mut_rem) = x.as_chunks_mut::<4>();
    for c in mut_chunks {
        let e0 = (c[0] - max_val).exp();
        let e1 = (c[1] - max_val).exp();
        let e2 = (c[2] - max_val).exp();
        let e3 = (c[3] - max_val).exp();
        c[0] = e0;
        c[1] = e1;
        c[2] = e2;
        c[3] = e3;
        s0 += f64::from(e0);
        s1 += f64::from(e1);
        s2 += f64::from(e2);
        s3 += f64::from(e3);
    }
    let mut sum = (s0 + s1) + (s2 + s3);
    for v in mut_rem {
        let e = (*v - max_val).exp();
        *v = e;
        sum += f64::from(e);
    }
    sum
}

#[inline]
fn scale_unrolled(x: &mut [f32], factor: f32) {
    let (norm_chunks, norm_rem) = x.as_chunks_mut::<4>();
    for c in norm_chunks {
        c[0] *= factor;
        c[1] *= factor;
        c[2] *= factor;
        c[3] *= factor;
    }
    for v in norm_rem {
        *v *= factor;
    }
}

/// Optimized candidate RMS normalization with pre-mutation validation,
/// short-slice dispatch, and 4x unrolled `f64` mean-square accumulation.
///
/// # Errors
///
/// - Returns [`KernelError::InvalidParameter`] when `eps` is not finite or
///   `eps <= 0.0`.
/// - Returns [`KernelError::LengthMismatch`] when slice lengths disagree.
pub fn rmsnorm(x: &[f32], weight: &[f32], eps: f32, out: &mut [f32]) -> Result<(), KernelError> {
    validate_rmsnorm_args(x, weight, eps, out)?;
    if x.is_empty() {
        return Ok(());
    }
    if x.len() <= SHORT_SLICE_THRESHOLD {
        rmsnorm_short(x, weight, eps, out);
        return Ok(());
    }
    let sum_sq = sum_squares_unrolled(x);
    let inv_rms = 1.0_f64 / (sum_sq / (x.len() as f64) + f64::from(eps)).sqrt();
    rmsnorm_write_unrolled(x, weight, inv_rms, out);
    Ok(())
}

#[inline]
fn validate_rmsnorm_args(
    x: &[f32],
    weight: &[f32],
    eps: f32,
    out: &[f32],
) -> Result<(), KernelError> {
    if !eps.is_finite() || eps <= 0.0 {
        return Err(KernelError::InvalidParameter { name: "eps" });
    }
    if x.len() != weight.len() {
        return Err(KernelError::LengthMismatch {
            expected: x.len(),
            actual: weight.len(),
        });
    }
    if x.len() != out.len() {
        return Err(KernelError::LengthMismatch {
            expected: x.len(),
            actual: out.len(),
        });
    }
    Ok(())
}

#[inline]
fn rmsnorm_short(x: &[f32], weight: &[f32], eps: f32, out: &mut [f32]) {
    let mut sum_sq = 0.0_f64;
    for &xi in x {
        let xd = f64::from(xi);
        sum_sq = fma_safe_f64(xd, xd, sum_sq);
    }
    let inv_rms = 1.0_f64 / (sum_sq / (x.len() as f64) + f64::from(eps)).sqrt();
    for ((o, &xi), &wi) in out.iter_mut().zip(x.iter()).zip(weight.iter()) {
        *o = (f64::from(xi) * inv_rms * f64::from(wi)) as f32;
    }
}

#[inline]
fn sum_squares_unrolled(x: &[f32]) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (x_chunks, x_rem) = x.as_chunks::<4>();
    for xc in x_chunks {
        let (x0, x1, x2, x3) = (
            f64::from(xc[0]),
            f64::from(xc[1]),
            f64::from(xc[2]),
            f64::from(xc[3]),
        );
        s0 = fma_safe_f64(x0, x0, s0);
        s1 = fma_safe_f64(x1, x1, s1);
        s2 = fma_safe_f64(x2, x2, s2);
        s3 = fma_safe_f64(x3, x3, s3);
    }
    let mut sum_sq = (s0 + s1) + (s2 + s3);
    for &xi in x_rem {
        let xd = f64::from(xi);
        sum_sq = fma_safe_f64(xd, xd, sum_sq);
    }
    sum_sq
}

#[inline]
fn rmsnorm_write_unrolled(x: &[f32], weight: &[f32], inv_rms: f64, out: &mut [f32]) {
    let (x_chunks, x_rem) = x.as_chunks::<4>();
    let (w_chunks, w_rem) = weight.as_chunks::<4>();
    let (o_chunks, o_rem) = out.as_chunks_mut::<4>();

    for ((xc, wc), oc) in x_chunks
        .iter()
        .zip(w_chunks.iter())
        .zip(o_chunks.iter_mut())
    {
        oc[0] = (f64::from(xc[0]) * inv_rms * f64::from(wc[0])) as f32;
        oc[1] = (f64::from(xc[1]) * inv_rms * f64::from(wc[1])) as f32;
        oc[2] = (f64::from(xc[2]) * inv_rms * f64::from(wc[2])) as f32;
        oc[3] = (f64::from(xc[3]) * inv_rms * f64::from(wc[3])) as f32;
    }
    for ((o, &xi), &wi) in o_rem.iter_mut().zip(x_rem.iter()).zip(w_rem.iter()) {
        *o = (f64::from(xi) * inv_rms * f64::from(wi)) as f32;
    }
}

/// Optimized candidate 32-element block 4-bit quantized dot product.
///
/// # Errors
///
/// - Returns [`KernelError::InvalidBlockDimension`] when `x.len()` is not a
///   multiple of [`Q4K_BLOCK_SIZE`].
/// - Returns [`KernelError::LengthMismatch`] when `scales.len()` or
///   `q4_nibbles.len()` disagrees with the block count.
pub fn q4k_dot(q4_nibbles: &[u8], scales: &[f32], x: &[f32]) -> Result<f32, KernelError> {
    if !x.len().is_multiple_of(Q4K_BLOCK_SIZE) {
        return Err(KernelError::InvalidBlockDimension {
            expected_multiple: Q4K_BLOCK_SIZE,
            actual: x.len(),
        });
    }
    let num_blocks = x.len() / Q4K_BLOCK_SIZE;
    if scales.len() != num_blocks {
        return Err(KernelError::LengthMismatch {
            expected: num_blocks,
            actual: scales.len(),
        });
    }
    let expected_bytes = num_blocks * Q4K_BYTES_PER_BLOCK;
    if q4_nibbles.len() != expected_bytes {
        return Err(KernelError::LengthMismatch {
            expected: expected_bytes,
            actual: q4_nibbles.len(),
        });
    }

    let mut total = 0.0_f32;
    for b in 0..num_blocks {
        let bytes = &q4_nibbles[b * Q4K_BYTES_PER_BLOCK..(b + 1) * Q4K_BYTES_PER_BLOCK];
        let xs = &x[b * Q4K_BLOCK_SIZE..(b + 1) * Q4K_BLOCK_SIZE];
        total = fma_safe(scales[b], q4k_block_dot(bytes, xs), total);
    }
    Ok(total)
}

#[inline]
fn q4k_block_dot(bytes: &[u8], xs: &[f32]) -> f32 {
    let (mut a0, mut a1, mut a2, mut a3) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for (chunk_idx, bc) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let base = chunk_idx * 4;
        let q0 = f32::from((bc[0] & 0x0F) as i8 - 8);
        let q1 = f32::from(((bc[0] >> 4) & 0x0F) as i8 - 8);
        let q2 = f32::from((bc[1] & 0x0F) as i8 - 8);
        let q3 = f32::from(((bc[1] >> 4) & 0x0F) as i8 - 8);
        a0 = fma_safe(q0, xs[base], a0);
        a1 = fma_safe(q1, xs[base + 1], a1);
        a2 = fma_safe(q2, xs[base + 2], a2);
        a3 = fma_safe(q3, xs[base + 3], a3);
    }
    (a0 + a1) + (a2 + a3)
}
