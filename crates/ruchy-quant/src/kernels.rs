//! Reference dequantization and dot-product kernels for `Q4_0` and `Q8_0`.
//!
//! All kernels fail closed on truncated or mismatched buffers, unaligned
//! element counts, and non-finite binary16 scale headers.

use crate::f16::f16_to_f32;
use crate::format::{
    QuantError, QuantFormat, Q4_0_BLOCK_BYTES, Q4_0_BLOCK_ELEMS, Q8_0_BLOCK_BYTES, Q8_0_BLOCK_ELEMS,
};

/// Dequantizes a single GGML `Q4_0` block (18 bytes) into 32 `f32` values.
///
/// GGML split-half nibble layout:
/// - Low nibbles of bytes `2..18` decode elements `0..16` as `((lo as i32) - 8) * d`.
/// - High nibbles of bytes `2..18` decode elements `16..32` as `((hi as i32) - 8) * d`.
pub fn dequant_q4_0_block(
    block: &[u8],
    out: &mut [f32; Q4_0_BLOCK_ELEMS],
) -> Result<(), QuantError> {
    if block.len() != Q4_0_BLOCK_BYTES {
        return Err(QuantError::InvalidBlockLength {
            format: QuantFormat::Q4_0,
            expected: Q4_0_BLOCK_BYTES,
            actual: block.len(),
        });
    }
    let bits = u16::from_le_bytes([block[0], block[1]]);
    let d = f16_to_f32(bits);
    if !d.is_finite() {
        return Err(QuantError::NonFiniteScale { block_idx: 0, bits });
    }
    for (j, &byte) in block[2..Q4_0_BLOCK_BYTES].iter().enumerate() {
        let lo = i32::from(byte & 0x0f) - 8;
        let hi = i32::from(byte >> 4) - 8;
        out[j] = (lo as f32) * d;
        out[j + 16] = (hi as f32) * d;
    }
    Ok(())
}

/// Dequantizes a single GGML `Q8_0` block (34 bytes) into 32 `f32` values.
///
/// Each signed byte `qs[j]` in bytes `2..34` decodes as `(qs[j] as f32) * d`.
pub fn dequant_q8_0_block(
    block: &[u8],
    out: &mut [f32; Q8_0_BLOCK_ELEMS],
) -> Result<(), QuantError> {
    if block.len() != Q8_0_BLOCK_BYTES {
        return Err(QuantError::InvalidBlockLength {
            format: QuantFormat::Q8_0,
            expected: Q8_0_BLOCK_BYTES,
            actual: block.len(),
        });
    }
    let bits = u16::from_le_bytes([block[0], block[1]]);
    let d = f16_to_f32(bits);
    if !d.is_finite() {
        return Err(QuantError::NonFiniteScale { block_idx: 0, bits });
    }
    for (j, &byte) in block[2..Q8_0_BLOCK_BYTES].iter().enumerate() {
        let q = byte as i8;
        out[j] = f32::from(q) * d;
    }
    Ok(())
}

fn validate_finite_activations(rhs: &[f32]) -> Result<(), QuantError> {
    for (elem_index, &x) in rhs.iter().enumerate() {
        if !x.is_finite() {
            return Err(QuantError::NonFiniteActivation { elem_index });
        }
    }
    Ok(())
}

/// Computes the dot product of a `Q4_0`-quantized vector against an `f32` slice.
///
/// Accumulates in exact scalar index order `0..rhs.len()`, matching sequential
/// `dequant_q4_0_block` followed by an `f32` dot product bit-for-bit. Fails
/// closed on non-finite `rhs` activations or non-finite accumulator overflow.
pub fn dot_q4_0_f32(blocks: &[u8], rhs: &[f32]) -> Result<f32, QuantError> {
    let expected_bytes = QuantFormat::Q4_0.checked_byte_len(rhs.len())?;
    if blocks.len() < expected_bytes {
        return Err(QuantError::TruncatedBuffer {
            format: QuantFormat::Q4_0,
            expected_bytes,
            actual_bytes: blocks.len(),
        });
    }
    if blocks.len() != expected_bytes {
        return Err(QuantError::BufferLengthMismatch {
            format: QuantFormat::Q4_0,
            expected_bytes,
            actual_bytes: blocks.len(),
        });
    }
    validate_finite_activations(rhs)?;

    let (block_chunks, _) = blocks.as_chunks::<Q4_0_BLOCK_BYTES>();
    let (rhs_chunks, _) = rhs.as_chunks::<Q4_0_BLOCK_ELEMS>();
    let mut acc = 0.0_f32;
    for (block_idx, (block, x_chunk)) in block_chunks.iter().zip(rhs_chunks.iter()).enumerate() {
        let bits = u16::from_le_bytes([block[0], block[1]]);
        let d = f16_to_f32(bits);
        if !d.is_finite() {
            return Err(QuantError::NonFiniteScale { block_idx, bits });
        }
        let qs = &block[2..Q4_0_BLOCK_BYTES];
        for (j, &byte) in qs.iter().enumerate() {
            let lo = i32::from(byte & 0x0f) - 8;
            acc += ((lo as f32) * d) * x_chunk[j];
        }
        for (j, &byte) in qs.iter().enumerate() {
            let hi = i32::from(byte >> 4) - 8;
            acc += ((hi as f32) * d) * x_chunk[j + 16];
        }
    }
    if !acc.is_finite() {
        return Err(QuantError::NonFiniteOutput);
    }
    Ok(acc)
}

/// Computes the dot product of a `Q8_0`-quantized vector against an `f32` slice.
///
/// Accumulates in exact scalar index order `0..rhs.len()`, matching sequential
/// `dequant_q8_0_block` followed by an `f32` dot product bit-for-bit. Fails
/// closed on non-finite `rhs` activations or non-finite accumulator overflow.
pub fn dot_q8_0_f32(blocks: &[u8], rhs: &[f32]) -> Result<f32, QuantError> {
    let expected_bytes = QuantFormat::Q8_0.checked_byte_len(rhs.len())?;
    if blocks.len() < expected_bytes {
        return Err(QuantError::TruncatedBuffer {
            format: QuantFormat::Q8_0,
            expected_bytes,
            actual_bytes: blocks.len(),
        });
    }
    if blocks.len() != expected_bytes {
        return Err(QuantError::BufferLengthMismatch {
            format: QuantFormat::Q8_0,
            expected_bytes,
            actual_bytes: blocks.len(),
        });
    }
    validate_finite_activations(rhs)?;

    let (block_chunks, _) = blocks.as_chunks::<Q8_0_BLOCK_BYTES>();
    let (rhs_chunks, _) = rhs.as_chunks::<Q8_0_BLOCK_ELEMS>();
    let mut acc = 0.0_f32;
    for (block_idx, (block, x_chunk)) in block_chunks.iter().zip(rhs_chunks.iter()).enumerate() {
        let bits = u16::from_le_bytes([block[0], block[1]]);
        let d = f16_to_f32(bits);
        if !d.is_finite() {
            return Err(QuantError::NonFiniteScale { block_idx, bits });
        }
        for (j, &byte) in block[2..Q8_0_BLOCK_BYTES].iter().enumerate() {
            let q = byte as i8;
            acc += (f32::from(q) * d) * x_chunk[j];
        }
    }
    if !acc.is_finite() {
        return Err(QuantError::NonFiniteOutput);
    }
    Ok(acc)
}
