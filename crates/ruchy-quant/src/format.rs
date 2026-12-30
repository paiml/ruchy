//! Checked quantization block layouts and index-bound verification.
//!
//! Block geometries match the GGML / Nagi-v3 quantized tensor formats.
//! All index and byte-length calculations use checked arithmetic and fail
//! closed on overflow, unaligned lengths, truncated buffers, or non-finite
//! scale headers.

use crate::f16::f16_to_f32;
use std::fmt;

/// Element count per `Q4_0` block.
pub const Q4_0_BLOCK_ELEMS: usize = 32;
/// Byte size per `Q4_0` block (2-byte f16 scale + 16 packed nibble bytes).
pub const Q4_0_BLOCK_BYTES: usize = 18;

/// Element count per `Q4K` super-block (8 sub-blocks of 32).
pub const Q4K_BLOCK_ELEMS: usize = 256;
/// Byte size per `Q4K` super-block (f16 d + f16 dmin + 12 scale bytes + 128 nibble bytes).
pub const Q4K_BLOCK_BYTES: usize = 144;
/// Sub-block count per `Q4K` super-block.
pub const Q4K_SUBBLOCKS: usize = 8;

/// Element count per `Q6K` super-block (16 sub-blocks of 16).
pub const Q6K_BLOCK_ELEMS: usize = 256;
/// Byte size per `Q6K` super-block (128 ql + 64 qh + 16 i8 scales + f16 d).
pub const Q6K_BLOCK_BYTES: usize = 210;
/// Sub-block count per `Q6K` super-block.
pub const Q6K_SUBBLOCKS: usize = 16;

/// Element count per `Q8_0` block.
pub const Q8_0_BLOCK_ELEMS: usize = 32;
/// Byte size per `Q8_0` block (2-byte f16 scale + 32 signed i8 quants).
pub const Q8_0_BLOCK_BYTES: usize = 34;

/// Supported block-quantized tensor layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuantFormat {
    /// 4-bit symmetric block quantization: 32 elements in 18 bytes.
    Q4_0,
    /// 4-bit K-quant super-block: 256 elements (8 sub-blocks of 32) in 144 bytes.
    Q4K,
    /// 6-bit K-quant super-block: 256 elements (16 sub-blocks of 16) in 210 bytes.
    Q6K,
    /// 8-bit symmetric block quantization: 32 elements in 34 bytes.
    Q8_0,
}

/// Failure modes for checked quantization layout, bounds, and kernel operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantError {
    /// Element count is not a multiple of the format's block size.
    UnalignedElemCount {
        format: QuantFormat,
        elems: usize,
        block_elems: usize,
    },
    /// Byte length is not a multiple of the format's block byte size.
    UnalignedByteLength {
        format: QuantFormat,
        byte_len: usize,
        block_bytes: usize,
    },
    /// Single block slice does not have the exact required byte length.
    InvalidBlockLength {
        format: QuantFormat,
        expected: usize,
        actual: usize,
    },
    /// Buffer is shorter than required for the requested block count.
    TruncatedBuffer {
        format: QuantFormat,
        expected_bytes: usize,
        actual_bytes: usize,
    },
    /// Buffer byte length does not match the element count of the paired vector.
    BufferLengthMismatch {
        format: QuantFormat,
        expected_bytes: usize,
        actual_bytes: usize,
    },
    /// Lane index is outside `0..block_elems`.
    LaneOutOfBounds {
        format: QuantFormat,
        lane: usize,
        block_elems: usize,
    },
    /// Sub-block index is outside `0..subblock_count`.
    SubblockOutOfBounds {
        format: QuantFormat,
        subblock_idx: usize,
        subblock_count: usize,
    },
    /// Checked `usize` multiplication or addition overflowed.
    ArithmeticOverflow,
    /// Block header contains an Inf or NaN binary16 scale.
    NonFiniteScale { block_idx: usize, bits: u16 },
    /// Input activation slice contains a NaN or infinite `f32` element.
    NonFiniteActivation { elem_index: usize },
    /// Accumulated dot-product output overflowed to a non-finite `f32`.
    NonFiniteOutput,
}

impl fmt::Display for QuantError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::UnalignedElemCount {
                format,
                elems,
                block_elems,
            } => write!(
                f,
                "{format:?}: element count {elems} is not a multiple of block size {block_elems}"
            ),
            Self::UnalignedByteLength {
                format,
                byte_len,
                block_bytes,
            } => write!(
                f,
                "{format:?}: byte length {byte_len} is not a multiple of block byte size {block_bytes}"
            ),
            Self::InvalidBlockLength {
                format,
                expected,
                actual,
            } => write!(
                f,
                "{format:?}: expected block of {expected} bytes, got {actual}"
            ),
            Self::TruncatedBuffer {
                format,
                expected_bytes,
                actual_bytes,
            } => write!(
                f,
                "{format:?}: truncated buffer (need {expected_bytes} bytes, got {actual_bytes})"
            ),
            Self::BufferLengthMismatch {
                format,
                expected_bytes,
                actual_bytes,
            } => write!(
                f,
                "{format:?}: buffer length mismatch (expected {expected_bytes} bytes, got {actual_bytes})"
            ),
            Self::LaneOutOfBounds {
                format,
                lane,
                block_elems,
            } => write!(
                f,
                "{format:?}: lane {lane} out of bounds for block size {block_elems}"
            ),
            Self::SubblockOutOfBounds {
                format,
                subblock_idx,
                subblock_count,
            } => write!(
                f,
                "{format:?}: sub-block {subblock_idx} out of bounds for {subblock_count} sub-blocks"
            ),
            Self::ArithmeticOverflow => write!(f, "quantization index arithmetic overflow"),
            Self::NonFiniteScale { block_idx, bits } => write!(
                f,
                "block {block_idx}: non-finite f16 scale header (0x{bits:04x})"
            ),
            Self::NonFiniteActivation { elem_index } => {
                write!(f, "activation element {elem_index}: non-finite f32 value")
            }
            Self::NonFiniteOutput => write!(f, "quantized dot product overflowed to non-finite f32"),
        }
    }
}

impl std::error::Error for QuantError {}

/// Verified index and byte-length bounds for a quantized block buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockBounds {
    pub format: QuantFormat,
    pub num_blocks: usize,
    pub total_elems: usize,
    pub total_subblocks: usize,
    pub required_bytes: usize,
}

impl QuantFormat {
    /// Number of scalar elements encoded by one block or super-block.
    #[must_use]
    pub const fn block_elems(self) -> usize {
        match self {
            Self::Q4_0 => Q4_0_BLOCK_ELEMS,
            Self::Q4K => Q4K_BLOCK_ELEMS,
            Self::Q6K => Q6K_BLOCK_ELEMS,
            Self::Q8_0 => Q8_0_BLOCK_ELEMS,
        }
    }

    /// Number of bytes occupied by one block or super-block.
    #[must_use]
    pub const fn block_bytes(self) -> usize {
        match self {
            Self::Q4_0 => Q4_0_BLOCK_BYTES,
            Self::Q4K => Q4K_BLOCK_BYTES,
            Self::Q6K => Q6K_BLOCK_BYTES,
            Self::Q8_0 => Q8_0_BLOCK_BYTES,
        }
    }

    /// Number of sub-blocks within one block or super-block.
    #[must_use]
    pub const fn subblock_count(self) -> usize {
        match self {
            Self::Q4_0 | Self::Q8_0 => 1,
            Self::Q4K => Q4K_SUBBLOCKS,
            Self::Q6K => Q6K_SUBBLOCKS,
        }
    }

    /// Number of scalar elements within one sub-block.
    #[must_use]
    pub const fn subblock_elems(self) -> usize {
        self.block_elems() / self.subblock_count()
    }

    /// Computes the exact byte length needed to store `elems` quantized elements.
    ///
    /// Fails closed if `elems` is not a multiple of `self.block_elems()` or if
    /// the byte count overflows `usize`.
    pub fn checked_byte_len(self, elems: usize) -> Result<usize, QuantError> {
        let block_elems = self.block_elems();
        if !elems.is_multiple_of(block_elems) {
            return Err(QuantError::UnalignedElemCount {
                format: self,
                elems,
                block_elems,
            });
        }
        let num_blocks = elems / block_elems;
        num_blocks
            .checked_mul(self.block_bytes())
            .ok_or(QuantError::ArithmeticOverflow)
    }

    /// Computes the flat scalar element offset `block_idx * block_elems + lane`.
    ///
    /// Fails closed if `lane >= self.block_elems()` or if either the
    /// multiplication or addition overflows `usize`.
    pub fn checked_elem_offset(self, block_idx: usize, lane: usize) -> Result<usize, QuantError> {
        let block_elems = self.block_elems();
        if lane >= block_elems {
            return Err(QuantError::LaneOutOfBounds {
                format: self,
                lane,
                block_elems,
            });
        }
        let base = block_idx
            .checked_mul(block_elems)
            .ok_or(QuantError::ArithmeticOverflow)?;
        base.checked_add(lane).ok_or(QuantError::ArithmeticOverflow)
    }

    /// Computes the byte offset `block_idx * block_bytes` of a block.
    pub fn checked_block_byte_offset(self, block_idx: usize) -> Result<usize, QuantError> {
        block_idx
            .checked_mul(self.block_bytes())
            .ok_or(QuantError::ArithmeticOverflow)
    }

    /// Computes the `[start, end)` scalar element range of a sub-block.
    pub fn checked_subblock_elem_range(
        self,
        block_idx: usize,
        subblock_idx: usize,
    ) -> Result<(usize, usize), QuantError> {
        let subblock_count = self.subblock_count();
        if subblock_idx >= subblock_count {
            return Err(QuantError::SubblockOutOfBounds {
                format: self,
                subblock_idx,
                subblock_count,
            });
        }
        let sub_elems = self.subblock_elems();
        let lane_start = subblock_idx
            .checked_mul(sub_elems)
            .ok_or(QuantError::ArithmeticOverflow)?;
        let start = self.checked_elem_offset(block_idx, lane_start)?;
        let end = start
            .checked_add(sub_elems)
            .ok_or(QuantError::ArithmeticOverflow)?;
        Ok((start, end))
    }
}

/// Verifies that `num_blocks` of `format` fit safely inside a buffer of
/// `byte_len` bytes without overflow, truncation, or unaligned trailing bytes.
///
/// Accepts aligned prefix buffers (`byte_len >= required_bytes` and
/// `byte_len.is_multiple_of(format.block_bytes())`), allowing callers to
/// validate a prefix of `num_blocks` blocks inside a larger block-aligned
/// tensor allocation. Callers requiring an exact buffer length should check
/// `bounds.required_bytes == byte_len`.
pub fn verify_subblock_index_bounds(
    format: QuantFormat,
    num_blocks: usize,
    byte_len: usize,
) -> Result<BlockBounds, QuantError> {
    let block_bytes = format.block_bytes();
    let required_bytes = num_blocks
        .checked_mul(block_bytes)
        .ok_or(QuantError::ArithmeticOverflow)?;
    let total_elems = num_blocks
        .checked_mul(format.block_elems())
        .ok_or(QuantError::ArithmeticOverflow)?;
    let total_subblocks = num_blocks
        .checked_mul(format.subblock_count())
        .ok_or(QuantError::ArithmeticOverflow)?;

    if byte_len < required_bytes {
        return Err(QuantError::TruncatedBuffer {
            format,
            expected_bytes: required_bytes,
            actual_bytes: byte_len,
        });
    }
    if !byte_len.is_multiple_of(block_bytes) {
        return Err(QuantError::UnalignedByteLength {
            format,
            byte_len,
            block_bytes,
        });
    }

    Ok(BlockBounds {
        format,
        num_blocks,
        total_elems,
        total_subblocks,
        required_bytes,
    })
}

fn check_f16_scale(block_idx: usize, bytes: [u8; 2]) -> Result<(), QuantError> {
    let bits = u16::from_le_bytes(bytes);
    if !f16_to_f32(bits).is_finite() {
        return Err(QuantError::NonFiniteScale { block_idx, bits });
    }
    Ok(())
}

fn check_block_scales(
    format: QuantFormat,
    block_idx: usize,
    block: &[u8],
) -> Result<(), QuantError> {
    match format {
        QuantFormat::Q4_0 | QuantFormat::Q8_0 => check_f16_scale(block_idx, [block[0], block[1]]),
        QuantFormat::Q4K => {
            check_f16_scale(block_idx, [block[0], block[1]])?;
            check_f16_scale(block_idx, [block[2], block[3]])
        }
        QuantFormat::Q6K => check_f16_scale(block_idx, [block[208], block[209]]),
    }
}

/// Verifies that every block in `bytes` is properly aligned for `format` and
/// contains only finite IEEE-754 binary16 scale headers.
///
/// Returns the number of verified blocks on success.
pub fn verify_buffer_scales(format: QuantFormat, bytes: &[u8]) -> Result<usize, QuantError> {
    let block_bytes = format.block_bytes();
    if !bytes.len().is_multiple_of(block_bytes) {
        return Err(QuantError::UnalignedByteLength {
            format,
            byte_len: bytes.len(),
            block_bytes,
        });
    }
    let num_blocks = bytes.len() / block_bytes;
    for (block_idx, block) in bytes.chunks_exact(block_bytes).enumerate() {
        check_block_scales(format, block_idx, block)?;
    }
    Ok(num_blocks)
}
