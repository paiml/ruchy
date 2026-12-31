//! Textbook scalar safe-Rust reference implementations for the seven
//! prioritized `aprender` hot-kernel targets.

use crate::KernelError;

/// Number of `f32` elements per 4-bit quantized block in [`q4k_dot`].
pub const Q4K_BLOCK_SIZE: usize = 32;

/// Number of packed nibble bytes per [`Q4K_BLOCK_SIZE`]-element block.
pub const Q4K_BYTES_PER_BLOCK: usize = Q4K_BLOCK_SIZE / 2;

/// Computes the scalar dot product of two equal-length `f32` slices.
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
    let mut acc = 0.0_f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        acc += x * y;
    }
    Ok(acc)
}

/// Returns the index of the first maximum element in `x`.
///
/// Ties are broken deterministically in favor of the earliest index (including
/// `-0.0` vs `+0.0`, since `+0.0 > -0.0` is `false`).
///
/// # Errors
///
/// Returns [`KernelError::NonFiniteInput`] with the index of the first `NaN`
/// element encountered. Infinite values (`+Inf`, `-Inf`) are ordered normally.
pub fn argmax(x: &[f32]) -> Result<Option<usize>, KernelError> {
    if x.is_empty() {
        return Ok(None);
    }
    let first = x[0];
    if first.is_nan() {
        return Err(KernelError::NonFiniteInput { index: 0 });
    }
    let mut best_idx = 0usize;
    let mut best_val = first;
    for (i, &v) in x.iter().enumerate().skip(1) {
        if v.is_nan() {
            return Err(KernelError::NonFiniteInput { index: i });
        }
        if v > best_val {
            best_val = v;
            best_idx = i;
        }
    }
    Ok(Some(best_idx))
}

/// Computes the cosine similarity between two equal-length `f32` slices.
///
/// Accumulates inner products and squared norms in `f64` to avoid intermediate
/// `f32` overflow on large finite magnitudes and underflow on subnormals.
/// Propagates `NaN` before the zero-norm guard; returns `0.0` when either
/// vector has zero L2 norm and all inputs are non-`NaN` (including empty slices).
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
    let mut dot_acc = 0.0_f64;
    let mut norm_a = 0.0_f64;
    let mut norm_b = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xd = f64::from(x);
        let yd = f64::from(y);
        dot_acc += xd * yd;
        norm_a += xd * xd;
        norm_b += yd * yd;
    }
    if dot_acc.is_nan() || norm_a.is_nan() || norm_b.is_nan() {
        return Ok(f32::NAN);
    }
    if norm_a == 0.0 || norm_b == 0.0 {
        return Ok(0.0);
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        return Ok(0.0);
    }
    Ok((dot_acc / denom) as f32)
}

/// Computes `y[i] += alpha * x[i]` in-place across the whole slice `y`.
///
/// Validates lengths before writing any element so an error leaves `y`
/// completely untouched.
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
    for (yi, &xi) in y.iter_mut().zip(x.iter()) {
        *yi += alpha * xi;
    }
    Ok(())
}

/// Computes numerically stable max-subtracted softmax in-place on `x`.
///
/// Validates that `x` is non-empty and contains only finite values before
/// mutating any element, guaranteeing `x` is untouched on error.
///
/// # Errors
///
/// - Returns [`KernelError::EmptyInput`] when `x.is_empty()`.
/// - Returns [`KernelError::NonFiniteInput`] with the first non-finite index
///   when any element is `NaN` or infinite.
pub fn softmax(x: &mut [f32]) -> Result<(), KernelError> {
    if x.is_empty() {
        return Err(KernelError::EmptyInput);
    }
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

/// Computes RMS normalization `out[i] = x[i] / sqrt(mean(x^2) + eps) * weight[i]`.
///
/// Accumulates mean-square in `f64` to prevent intermediate `f32` overflow on
/// large finite magnitudes. Validates `eps` and all slice lengths before
/// mutating `out`, guaranteeing `out` is completely untouched on error.
///
/// # Errors
///
/// - Returns [`KernelError::InvalidParameter`] when `eps` is not finite or
///   `eps <= 0.0`.
/// - Returns [`KernelError::LengthMismatch`] when `weight.len() != x.len()` or
///   `out.len() != x.len()`.
pub fn rmsnorm(x: &[f32], weight: &[f32], eps: f32, out: &mut [f32]) -> Result<(), KernelError> {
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
    if x.is_empty() {
        return Ok(());
    }
    let mut sum_sq = 0.0_f64;
    for &xi in x {
        let xd = f64::from(xi);
        sum_sq += xd * xd;
    }
    let mean_sq = sum_sq / (x.len() as f64);
    let inv_rms = 1.0_f64 / (mean_sq + f64::from(eps)).sqrt();
    for ((o, &xi), &wi) in out.iter_mut().zip(x.iter()).zip(weight.iter()) {
        *o = (f64::from(xi) * inv_rms * f64::from(wi)) as f32;
    }
    Ok(())
}

/// Computes a 32-element block 4-bit quantized dot product.
///
/// Each byte in `q4_nibbles` encodes two centered 4-bit signed weights:
/// low nibble `(byte & 0x0F) as i8 - 8` for index `2 * j`, and high nibble
/// `((byte >> 4) & 0x0F) as i8 - 8` for index `2 * j + 1`. Each 32-element
/// block is multiplied by its corresponding entry in `scales`.
///
/// # Errors
///
/// - Returns [`KernelError::InvalidBlockDimension`] when `x.len()` is not a
///   multiple of [`Q4K_BLOCK_SIZE`].
/// - Returns [`KernelError::LengthMismatch`] when `scales.len()` does not match
///   the number of blocks or `q4_nibbles.len()` does not match
///   `num_blocks * Q4K_BYTES_PER_BLOCK`.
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
        let scale = scales[b];
        let bytes = &q4_nibbles[b * Q4K_BYTES_PER_BLOCK..(b + 1) * Q4K_BYTES_PER_BLOCK];
        let xs = &x[b * Q4K_BLOCK_SIZE..(b + 1) * Q4K_BLOCK_SIZE];
        let mut block_acc = 0.0_f32;
        for (j, &byte) in bytes.iter().enumerate() {
            let q_lo = f32::from((byte & 0x0F) as i8 - 8);
            let q_hi = f32::from(((byte >> 4) & 0x0F) as i8 - 8);
            block_acc += q_lo * xs[2 * j] + q_hi * xs[2 * j + 1];
        }
        total += scale * block_acc;
    }
    Ok(total)
}
