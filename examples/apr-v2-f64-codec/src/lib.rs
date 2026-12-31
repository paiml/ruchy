//! Standalone, zero-dependency APR v2 binary F64 golden fixture codec (Refs #771).
//!
//! This crate implements a strict, safe-Rust binary codec for little-endian
//! IEEE-754 `f64` tensors in the APR v2 wire format, together with pure-Rust
//! IEEE 802.3 CRC32 and FIPS 180-4 SHA-256 verification over frozen golden
//! fixtures.
//!
//! # Wire Layout
//!
//! All multi-byte integers and IEEE-754 `f64` values are little-endian:
//!
//! 1. `magic`: 4 bytes (`b"APR2"`)
//! 2. `version`: `u16` (`== 2`)
//! 3. `flags`: `u16` (`== 0`)
//! 4. `name_len`: `u16` (`1..=128`)
//! 5. `name`: `name_len` bytes (valid UTF-8 strict ASCII identifier `[A-Za-z_][A-Za-z0-9_]*`)
//! 6. `rank`: `u8` (`1..=4`)
//! 7. `shape`: `rank * 8` bytes (`u64` LE per axis, each `>= 1`)
//! 8. `values`: `product(shape) * 8` bytes (IEEE-754 `f64` LE, bit-exact)
//! 9. `crc32`: `u32` LE (IEEE 802.3 CRC32 over all preceding bytes)

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::error::Error;
use std::fmt;

/// 4-byte wire magic header identifying APR v2 frames.
pub const MAGIC: [u8; 4] = *b"APR2";

/// Supported APR wire format version.
pub const FORMAT_VERSION: u16 = 2;

/// Expected wire flags field (must be zero).
pub const EXPECTED_FLAGS: u16 = 0;

/// Maximum permitted tensor name length in bytes.
pub const MAX_NAME_LEN: usize = 128;

/// Minimum permitted tensor rank.
pub const MIN_RANK: usize = 1;

/// Maximum permitted tensor rank.
pub const MAX_RANK: usize = 4;

/// Maximum permitted element count across all dimensions.
pub const MAX_ELEMENTS: usize = 65_536;

/// Maximum permitted total wire frame size in bytes.
///
/// Equals the exact worst-case size of a valid frame:
/// 4 (magic) + 2 (version) + 2 (flags) + 2 (name_len) + 128 (max name)
/// + 1 (rank) + 32 (max rank 4 * 8) + 524_288 (65_536 * 8) + 4 (crc32).
pub const MAX_WIRE_BYTES: usize =
    4 + 2 + 2 + 2 + MAX_NAME_LEN + 1 + (MAX_RANK * 8) + (MAX_ELEMENTS * 8) + 4;

/// Reflected IEEE 802.3 CRC32 polynomial (`0xEDB88320`).
pub const CRC32_POLY: u32 = 0xEDB8_8320;

/// Minimum byte length of any syntactically possible APR v2 frame header + CRC.
///
/// 4 (magic) + 2 (version) + 2 (flags) + 2 (name_len) + 1 (min name)
/// + 1 (rank) + 8 (min rank 1 * 8) + 8 (min 1 element) + 4 (crc32).
const MIN_FRAME_BYTES: usize = 4 + 2 + 2 + 2 + 1 + 1 + 8 + 8 + 4;

/// Errors returned when validating, encoding, decoding, or verifying APR v2 frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// Wire magic did not match `b"APR2"`.
    InvalidMagic([u8; 4]),
    /// Wire format version was not `2`.
    UnsupportedVersion(u16),
    /// Wire flags field was non-zero.
    UnsupportedFlags(u16),
    /// Tensor name violated UTF-8, length, or strict ASCII identifier rules.
    InvalidName(&'static str),
    /// Tensor rank was outside `1..=4`.
    InvalidRank(usize),
    /// One of the shape dimensions was zero.
    ZeroDimension {
        /// Zero-based axis index.
        axis: usize,
    },
    /// Multiplying shape dimensions overflowed `usize`.
    ShapeOverflow,
    /// Shape element product exceeded [`MAX_ELEMENTS`].
    TooManyElements {
        /// Computed element count.
        count: usize,
        /// Configured upper bound.
        max: usize,
    },
    /// Total wire frame length exceeded [`MAX_WIRE_BYTES`].
    WireSizeExceeded {
        /// Observed or computed wire byte length.
        actual: usize,
        /// Configured upper bound.
        max: usize,
    },
    /// Input buffer was shorter than required.
    TruncatedInput {
        /// Minimum or exact expected byte count.
        expected: usize,
        /// Actual byte count provided.
        actual: usize,
    },
    /// Input buffer contained trailing bytes past the CRC32 trailer.
    TrailingBytes {
        /// Exact expected frame byte count.
        expected: usize,
        /// Actual byte count provided.
        actual: usize,
    },
    /// Tensor value slice length did not match the shape element product.
    PayloadLengthMismatch {
        /// Expected element count from shape.
        expected: usize,
        /// Actual `values.len()`.
        actual: usize,
    },
    /// Trailing IEEE CRC32 did not match the computed frame checksum.
    CrcMismatch {
        /// CRC32 stored in the frame trailer.
        expected: u32,
        /// CRC32 computed over the frame body.
        actual: u32,
    },
    /// Checked pre-allocation (`try_reserve_exact`) failed.
    AllocationFailed {
        /// Requested element or byte count.
        requested: usize,
    },
    /// Round-trip decode did not match the original tensor bit-for-bit.
    RoundTripMismatch {
        /// Name of the failing fixture.
        name: String,
    },
    /// Encoded golden fixture digest did not match the frozen SHA-256 or CRC32.
    GoldenDigestMismatch {
        /// Name of the failing fixture.
        name: String,
        /// Expected digest description.
        expected: String,
        /// Actual computed digest description.
        actual: String,
    },
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic(m) => write!(f, "invalid APR2 magic: {m:02x?}"),
            Self::UnsupportedVersion(v) => {
                write!(f, "unsupported APR version {v} (expected {FORMAT_VERSION})")
            }
            Self::UnsupportedFlags(fl) => {
                write!(f, "unsupported APR flags 0x{fl:04x} (expected 0x0000)")
            }
            Self::InvalidName(reason) => write!(f, "invalid tensor name: {reason}"),
            Self::InvalidRank(r) => {
                write!(f, "invalid rank {r} (expected {MIN_RANK}..={MAX_RANK})")
            }
            Self::ZeroDimension { axis } => write!(f, "shape axis {axis} must be >= 1"),
            Self::ShapeOverflow => write!(f, "shape element product overflowed usize"),
            Self::TooManyElements { count, max } => {
                write!(f, "element count {count} exceeds maximum {max}")
            }
            Self::WireSizeExceeded { actual, max } => {
                write!(f, "wire size {actual} bytes exceeds maximum {max} bytes")
            }
            Self::TruncatedInput { expected, actual } => {
                write!(
                    f,
                    "truncated input: expected {expected} bytes, got {actual}"
                )
            }
            Self::TrailingBytes { expected, actual } => {
                write!(f, "trailing bytes: expected {expected} bytes, got {actual}")
            }
            Self::PayloadLengthMismatch { expected, actual } => {
                write!(
                    f,
                    "payload length mismatch: shape expects {expected} elements, got {actual}"
                )
            }
            Self::CrcMismatch { expected, actual } => {
                write!(
                    f,
                    "CRC32 mismatch: frame has 0x{expected:08x}, computed 0x{actual:08x}"
                )
            }
            Self::AllocationFailed { requested } => {
                write!(f, "allocation failed for {requested} items")
            }
            Self::RoundTripMismatch { name } => {
                write!(f, "bit-exact round-trip mismatch for fixture '{name}'")
            }
            Self::GoldenDigestMismatch {
                name,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "golden digest mismatch for fixture '{name}': expected {expected}, got {actual}"
                )
            }
        }
    }
}

impl Error for CodecError {}

/// An APR v2 binary IEEE-754 `f64` tensor.
#[derive(Debug, Clone)]
pub struct AprF64Tensor {
    /// Validated ASCII identifier tensor name (`1..=128` bytes).
    pub name: String,
    /// Tensor dimensions (`1..=4` axes, each `>= 1`).
    pub shape: Vec<usize>,
    /// Row-major IEEE-754 `f64` elements.
    pub values: Vec<f64>,
}

/// Verification receipt for one golden fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldenFixtureDigest {
    /// Fixture tensor name.
    pub name: &'static str,
    /// Encoded APR v2 wire length in bytes.
    pub wire_bytes: usize,
    /// IEEE 802.3 CRC32 of the frame body (excluding trailing 4-byte CRC32).
    pub crc32: u32,
    /// Lowercase hex FIPS 180-4 SHA-256 digest of the complete wire frame.
    pub sha256_hex: String,
}

/// Validates a tensor name against UTF-8, length (`1..=128`), and strict ASCII
/// identifier rules (`[A-Za-z_][A-Za-z0-9_]*`), excluding all control bytes,
/// whitespace, non-ASCII characters, and Unicode Bidi controls.
pub fn validate_name_bytes(bytes: &[u8]) -> Result<&str, CodecError> {
    if bytes.is_empty() {
        return Err(CodecError::InvalidName("name must be non-empty"));
    }
    if bytes.len() > MAX_NAME_LEN {
        return Err(CodecError::InvalidName("name exceeds 128 bytes"));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| CodecError::InvalidName("name is not valid UTF-8"))?;
    let raw = text.as_bytes();
    let first = raw[0];
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Err(CodecError::InvalidName(
            "name must start with an ASCII letter or underscore",
        ));
    }
    for &b in &raw[1..] {
        if !(b.is_ascii_alphanumeric() || b == b'_') {
            return Err(CodecError::InvalidName(
                "name must contain only ASCII letters, digits, or underscores",
            ));
        }
    }
    Ok(text)
}

/// Computes the checked element product of `shape`, enforcing rank `1..=4`,
/// non-zero dimensions, `usize` overflow checks, and `<= MAX_ELEMENTS`.
pub fn checked_shape_elements(shape: &[usize]) -> Result<usize, CodecError> {
    if !(MIN_RANK..=MAX_RANK).contains(&shape.len()) {
        return Err(CodecError::InvalidRank(shape.len()));
    }
    let mut product: usize = 1;
    for (axis, &dim) in shape.iter().enumerate() {
        if dim == 0 {
            return Err(CodecError::ZeroDimension { axis });
        }
        product = product.checked_mul(dim).ok_or(CodecError::ShapeOverflow)?;
    }
    if product > MAX_ELEMENTS {
        return Err(CodecError::TooManyElements {
            count: product,
            max: MAX_ELEMENTS,
        });
    }
    Ok(product)
}

/// Computes total wire byte size for a validated header and element count,
/// checking for overflow and enforcing `<= MAX_WIRE_BYTES`.
fn checked_wire_len(name_len: usize, rank: usize, elem_count: usize) -> Result<usize, CodecError> {
    let header_len = 4usize
        .checked_add(2)
        .and_then(|v| v.checked_add(2))
        .and_then(|v| v.checked_add(2))
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(1))
        .and_then(|v| v.checked_add(rank.checked_mul(8)?))
        .ok_or(CodecError::ShapeOverflow)?;
    let payload_len = elem_count.checked_mul(8).ok_or(CodecError::ShapeOverflow)?;
    let total = header_len
        .checked_add(payload_len)
        .and_then(|v| v.checked_add(4))
        .ok_or(CodecError::ShapeOverflow)?;
    if total > MAX_WIRE_BYTES {
        return Err(CodecError::WireSizeExceeded {
            actual: total,
            max: MAX_WIRE_BYTES,
        });
    }
    Ok(total)
}

/// Parsed and validated APR v2 header offsets before heap allocation.
struct ParsedHeader<'a> {
    name_str: &'a str,
    rank: usize,
    shape_start: usize,
    payload_start: usize,
}

fn validate_fixed_prefix(bytes: &[u8]) -> Result<usize, CodecError> {
    if bytes.len() > MAX_WIRE_BYTES {
        return Err(CodecError::WireSizeExceeded {
            actual: bytes.len(),
            max: MAX_WIRE_BYTES,
        });
    }
    if bytes.len() < MIN_FRAME_BYTES {
        return Err(CodecError::TruncatedInput {
            expected: MIN_FRAME_BYTES,
            actual: bytes.len(),
        });
    }

    let magic: [u8; 4] = [bytes[0], bytes[1], bytes[2], bytes[3]];
    if magic != MAGIC {
        return Err(CodecError::InvalidMagic(magic));
    }

    let version = u16::from_le_bytes([bytes[4], bytes[5]]);
    if version != FORMAT_VERSION {
        return Err(CodecError::UnsupportedVersion(version));
    }

    let flags = u16::from_le_bytes([bytes[6], bytes[7]]);
    if flags != EXPECTED_FLAGS {
        return Err(CodecError::UnsupportedFlags(flags));
    }

    Ok(usize::from(u16::from_le_bytes([bytes[8], bytes[9]])))
}

fn parse_header(bytes: &[u8]) -> Result<ParsedHeader<'_>, CodecError> {
    let name_len = validate_fixed_prefix(bytes)?;
    if name_len == 0 {
        return Err(CodecError::InvalidName("name must be non-empty"));
    }
    if name_len > MAX_NAME_LEN {
        return Err(CodecError::InvalidName("name exceeds 128 bytes"));
    }

    let name_end = 10usize
        .checked_add(name_len)
        .ok_or(CodecError::ShapeOverflow)?;
    let min_after_name = name_end.checked_add(5).ok_or(CodecError::ShapeOverflow)?;
    if bytes.len() < min_after_name {
        return Err(CodecError::TruncatedInput {
            expected: min_after_name,
            actual: bytes.len(),
        });
    }

    let name_str = validate_name_bytes(&bytes[10..name_end])?;
    let rank = usize::from(bytes[name_end]);
    if !(MIN_RANK..=MAX_RANK).contains(&rank) {
        return Err(CodecError::InvalidRank(rank));
    }

    let shape_start = name_end + 1;
    let payload_start = shape_start
        .checked_add(rank * 8)
        .ok_or(CodecError::ShapeOverflow)?;
    let min_after_shape = payload_start
        .checked_add(4)
        .ok_or(CodecError::ShapeOverflow)?;
    if bytes.len() < min_after_shape {
        return Err(CodecError::TruncatedInput {
            expected: min_after_shape,
            actual: bytes.len(),
        });
    }

    Ok(ParsedHeader {
        name_str,
        rank,
        shape_start,
        payload_start,
    })
}

fn parse_shape_stack(
    bytes: &[u8],
    shape_start: usize,
    rank: usize,
) -> Result<([usize; MAX_RANK], usize), CodecError> {
    let mut dims_u64 = [0u64; MAX_RANK];
    for (axis, slot) in dims_u64.iter_mut().enumerate().take(rank) {
        let off = shape_start + axis * 8;
        let dim_u64 = u64::from_le_bytes([
            bytes[off],
            bytes[off + 1],
            bytes[off + 2],
            bytes[off + 3],
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ]);
        if dim_u64 == 0 {
            return Err(CodecError::ZeroDimension { axis });
        }
        *slot = dim_u64;
    }

    let mut product_u64: u64 = 1;
    for &dim_u64 in dims_u64.iter().take(rank) {
        product_u64 = product_u64
            .checked_mul(dim_u64)
            .ok_or(CodecError::ShapeOverflow)?;
    }

    let mut shape_arr = [0usize; MAX_RANK];
    for axis in 0..rank {
        shape_arr[axis] = usize::try_from(dims_u64[axis]).map_err(|_| CodecError::ShapeOverflow)?;
    }
    let elem_count = checked_shape_elements(&shape_arr[..rank])?;
    debug_assert_eq!(elem_count as u64, product_u64);
    Ok((shape_arr, elem_count))
}

fn verify_frame_length_and_crc(bytes: &[u8], expected_wire: usize) -> Result<(), CodecError> {
    if bytes.len() < expected_wire {
        return Err(CodecError::TruncatedInput {
            expected: expected_wire,
            actual: bytes.len(),
        });
    }
    if bytes.len() > expected_wire {
        return Err(CodecError::TrailingBytes {
            expected: expected_wire,
            actual: bytes.len(),
        });
    }

    let crc_offset = expected_wire - 4;
    let expected_crc = u32::from_le_bytes([
        bytes[crc_offset],
        bytes[crc_offset + 1],
        bytes[crc_offset + 2],
        bytes[crc_offset + 3],
    ]);
    let computed_crc = crc32_ieee(&bytes[..crc_offset]);
    if expected_crc != computed_crc {
        return Err(CodecError::CrcMismatch {
            expected: expected_crc,
            actual: computed_crc,
        });
    }
    Ok(())
}

fn decode_f64_payload(
    bytes: &[u8],
    payload_start: usize,
    elem_count: usize,
) -> Result<Vec<f64>, CodecError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(elem_count)
        .map_err(|_| CodecError::AllocationFailed {
            requested: elem_count,
        })?;
    for idx in 0..elem_count {
        let off = payload_start + idx * 8;
        let bits = u64::from_le_bytes([
            bytes[off],
            bytes[off + 1],
            bytes[off + 2],
            bytes[off + 3],
            bytes[off + 4],
            bytes[off + 5],
            bytes[off + 6],
            bytes[off + 7],
        ]);
        values.push(f64::from_bits(bits));
    }
    Ok(values)
}

impl AprF64Tensor {
    /// Constructs a new [`AprF64Tensor`] after validating all structural invariants.
    pub fn new(
        name: impl Into<String>,
        shape: Vec<usize>,
        values: Vec<f64>,
    ) -> Result<Self, CodecError> {
        let tensor = Self {
            name: name.into(),
            shape,
            values,
        };
        tensor.validate()?;
        Ok(tensor)
    }

    /// Validates tensor name, shape, checked element product, payload length,
    /// and wire size bound. Returns the element count on success.
    pub fn validate(&self) -> Result<usize, CodecError> {
        let _ = validate_name_bytes(self.name.as_bytes())?;
        let elem_count = checked_shape_elements(&self.shape)?;
        if self.values.len() != elem_count {
            return Err(CodecError::PayloadLengthMismatch {
                expected: elem_count,
                actual: self.values.len(),
            });
        }
        let _ = checked_wire_len(self.name.len(), self.shape.len(), elem_count)?;
        Ok(elem_count)
    }

    /// Returns the checked element count if the tensor shape is valid.
    pub fn element_count(&self) -> Option<usize> {
        checked_shape_elements(&self.shape).ok()
    }

    /// Compares two tensors for exact equality, including bit-exact `f64::to_bits`
    /// comparison so `-0.0` vs `+0.0` and distinct `NaN` payloads are distinguished.
    pub fn bit_eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.shape == other.shape
            && self.values.len() == other.values.len()
            && self
                .values
                .iter()
                .zip(other.values.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits())
    }

    /// Encodes the tensor into the strict APR v2 binary wire format.
    pub fn encode(&self) -> Result<Vec<u8>, CodecError> {
        let elem_count = self.validate()?;
        let total_len = checked_wire_len(self.name.len(), self.shape.len(), elem_count)?;

        let mut buf = Vec::new();
        buf.try_reserve_exact(total_len)
            .map_err(|_| CodecError::AllocationFailed {
                requested: total_len,
            })?;

        buf.extend_from_slice(&MAGIC);
        buf.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        buf.extend_from_slice(&EXPECTED_FLAGS.to_le_bytes());

        let name_len_u16 = u16::try_from(self.name.len())
            .map_err(|_| CodecError::InvalidName("name exceeds 128 bytes"))?;
        buf.extend_from_slice(&name_len_u16.to_le_bytes());
        buf.extend_from_slice(self.name.as_bytes());

        let rank_u8 = u8::try_from(self.shape.len())
            .map_err(|_| CodecError::InvalidRank(self.shape.len()))?;
        buf.push(rank_u8);

        for &dim in &self.shape {
            let dim_u64 = u64::try_from(dim).map_err(|_| CodecError::ShapeOverflow)?;
            buf.extend_from_slice(&dim_u64.to_le_bytes());
        }

        for &val in &self.values {
            buf.extend_from_slice(&val.to_bits().to_le_bytes());
        }

        let crc = crc32_ieee(&buf);
        buf.extend_from_slice(&crc.to_le_bytes());
        Ok(buf)
    }

    /// Decodes an APR v2 binary wire frame, verifying caps, framing, and CRC32
    /// before allocating the decoded tensor fields.
    pub fn decode(bytes: &[u8]) -> Result<Self, CodecError> {
        let hdr = parse_header(bytes)?;
        let (shape_arr, elem_count) = parse_shape_stack(bytes, hdr.shape_start, hdr.rank)?;
        let expected_wire = checked_wire_len(hdr.name_str.len(), hdr.rank, elem_count)?;
        verify_frame_length_and_crc(bytes, expected_wire)?;

        let mut name = String::new();
        name.try_reserve_exact(hdr.name_str.len())
            .map_err(|_| CodecError::AllocationFailed {
                requested: hdr.name_str.len(),
            })?;
        name.push_str(hdr.name_str);

        let mut shape = Vec::new();
        shape
            .try_reserve_exact(hdr.rank)
            .map_err(|_| CodecError::AllocationFailed {
                requested: hdr.rank,
            })?;
        shape.extend_from_slice(&shape_arr[..hdr.rank]);

        let values = decode_f64_payload(bytes, hdr.payload_start, elem_count)?;
        Ok(Self {
            name,
            shape,
            values,
        })
    }
}

/// Computes the standard IEEE 802.3 CRC32 (`0xEDB88320`) of `data`.
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (CRC32_POLY & mask);
        }
    }
    !crc
}

/// Computes the FIPS 180-4 SHA-256 digest of `data` in pure safe Rust.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let compress = |state: &mut [u32; 8], block: &[u8; 64]| {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let off = i * 4;
            *slot =
                u32::from_be_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(hh);
    };

    let (blocks, rem) = data.as_chunks::<64>();
    for block in blocks {
        compress(&mut h, block);
    }

    let mut final_block = [0u8; 64];
    final_block[..rem.len()].copy_from_slice(rem);
    final_block[rem.len()] = 0x80;

    let bit_len: u64 = (data.len() as u64).wrapping_mul(8);
    if rem.len() >= 56 {
        compress(&mut h, &final_block);
        final_block = [0u8; 64];
    }
    final_block[56..64].copy_from_slice(&bit_len.to_be_bytes());
    compress(&mut h, &final_block);

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Computes the lowercase hexadecimal SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = sha256(data);
    let mut out = String::with_capacity(64);
    for &b in &digest {
        out.push(HEX[usize::from(b >> 4)] as char);
        out.push(HEX[usize::from(b & 0x0f)] as char);
    }
    out
}

struct GoldenSpec {
    name: &'static str,
    wire_bytes: usize,
    crc32: u32,
    sha256_hex: &'static str,
}

/// Frozen golden fixture expectations locked against the deterministic encoder.
const GOLDEN_SPECS: &[GoldenSpec] = &[
    GoldenSpec {
        name: "special_f64_bits",
        wire_bytes: 159,
        crc32: 0x21db_8f94,
        sha256_hex: "5518e3183850f6e05f73fd5676a578fccff896c227516c984f7999c956e4e94e",
    },
    GoldenSpec {
        name: "matrix_2x3",
        wire_bytes: 89,
        crc32: 0x303a_c206,
        sha256_hex: "da5119aa4eadcf37e83c6857eb550e726cda18c9b8262d13382f521cd28aad81",
    },
    GoldenSpec {
        name: "tensor_3d_ramp",
        wire_bytes: 149,
        crc32: 0x221c_07f4,
        sha256_hex: "8a68c3b8f0e09bad6802d0200df50d25d1f90043081ac365e676b4e15b2b7c58",
    },
    GoldenSpec {
        name: "tensor_4d_unit",
        wire_bytes: 93,
        crc32: 0x410c_dd09,
        sha256_hex: "dfa429e2dc0b2f8170fcf009af03c8f8a0ccf7ce678abcf799d6caa273407318",
    },
];

/// Builds the deterministic suite of golden APR v2 F64 fixtures covering
/// ranks 1..=4 and all IEEE-754 special bit patterns.
pub fn golden_fixtures() -> Vec<AprF64Tensor> {
    vec![
        AprF64Tensor {
            name: String::from("special_f64_bits"),
            shape: vec![15],
            values: vec![
                0.0_f64,
                -0.0_f64,
                1.0_f64,
                -1.0_f64,
                f64::from_bits(0x0000_0000_0000_0001), // smallest positive subnormal
                f64::from_bits(0x000F_FFFF_FFFF_FFFF), // largest positive subnormal
                f64::from_bits(0x8000_0000_0000_0001), // smallest negative subnormal
                f64::MIN_POSITIVE,
                f64::MAX,
                f64::MIN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::from_bits(0x7FF8_0000_0000_0000), // canonical quiet NaN
                f64::from_bits(0x7FF8_1234_5678_9ABC), // positive payload NaN
                f64::from_bits(0xFFF8_DEAD_BEEF_CAFE), // negative payload NaN
            ],
        },
        AprF64Tensor {
            name: String::from("matrix_2x3"),
            shape: vec![2, 3],
            values: vec![-2.5, -0.25, 0.0, 0.5, 1.25, 3.125],
        },
        AprF64Tensor {
            name: String::from("tensor_3d_ramp"),
            shape: vec![2, 2, 3],
            values: vec![
                -6.0, -5.0, -4.0, -3.0, -2.0, -1.0, 0.5, 1.5, 2.5, 3.5, 4.5, 5.5,
            ],
        },
        AprF64Tensor {
            name: String::from("tensor_4d_unit"),
            shape: vec![1, 2, 1, 2],
            values: vec![1.0, -0.0, f64::MIN_POSITIVE, f64::MAX],
        },
    ]
}

/// Encodes, decodes, checks bit-exact `f64::to_bits()` round-trip parity, and
/// verifies frozen IEEE CRC32 + SHA-256 digests across all golden fixtures.
pub fn verify_all() -> Result<Vec<GoldenFixtureDigest>, CodecError> {
    let fixtures = golden_fixtures();
    if fixtures.len() != GOLDEN_SPECS.len() {
        return Err(CodecError::GoldenDigestMismatch {
            name: String::from("golden_suite"),
            expected: format!("{} fixtures", GOLDEN_SPECS.len()),
            actual: format!("{} fixtures", fixtures.len()),
        });
    }
    let mut receipts = Vec::with_capacity(fixtures.len());

    for (fixture, spec) in fixtures.iter().zip(GOLDEN_SPECS.iter()) {
        if fixture.name != spec.name {
            return Err(CodecError::GoldenDigestMismatch {
                name: fixture.name.clone(),
                expected: spec.name.to_string(),
                actual: fixture.name.clone(),
            });
        }
        let encoded = fixture.encode()?;
        let decoded = AprF64Tensor::decode(&encoded)?;
        if !fixture.bit_eq(&decoded) {
            return Err(CodecError::RoundTripMismatch {
                name: fixture.name.clone(),
            });
        }

        let crc_offset = encoded.len() - 4;
        let crc = crc32_ieee(&encoded[..crc_offset]);
        let digest = sha256_hex(&encoded);

        if encoded.len() != spec.wire_bytes || crc != spec.crc32 || digest != spec.sha256_hex {
            return Err(CodecError::GoldenDigestMismatch {
                name: fixture.name.clone(),
                expected: format!(
                    "len={} crc32=0x{:08x} sha256={}",
                    spec.wire_bytes, spec.crc32, spec.sha256_hex
                ),
                actual: format!("len={} crc32=0x{crc:08x} sha256={digest}", encoded.len()),
            });
        }

        receipts.push(GoldenFixtureDigest {
            name: spec.name,
            wire_bytes: encoded.len(),
            crc32: crc,
            sha256_hex: digest,
        });
    }

    Ok(receipts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_ieee_check_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32_ieee(b""), 0x0000_0000);
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 55-byte boundary (single final block) and 64-byte exact block boundary
        assert_eq!(
            sha256_hex(&[b'a'; 55]),
            "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"
        );
        assert_eq!(
            sha256_hex(&[b'a'; 64]),
            "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"
        );
    }

    #[test]
    fn verify_all_golden_fixtures_pass() {
        let receipts = verify_all().expect("all golden fixtures must verify");
        assert_eq!(receipts.len(), 4);
    }

    #[test]
    fn bit_eq_distinguishes_signed_zero_and_nan_payloads() {
        let pos_zero = AprF64Tensor::new("z", vec![1], vec![0.0]).expect("pos zero");
        let neg_zero = AprF64Tensor::new("z", vec![1], vec![-0.0]).expect("neg zero");
        assert!(!pos_zero.bit_eq(&neg_zero));

        let nan_a = AprF64Tensor::new("n", vec![1], vec![f64::from_bits(0x7FF8_0000_0000_0000)])
            .expect("nan a");
        let nan_b = AprF64Tensor::new("n", vec![1], vec![f64::from_bits(0x7FF8_0000_0000_0001)])
            .expect("nan b");
        assert!(nan_a.bit_eq(&nan_a));
        assert!(!nan_a.bit_eq(&nan_b));
    }

    #[test]
    fn max_elements_boundary_round_trips() {
        let values: Vec<f64> = (0..MAX_ELEMENTS).map(|i| i as f64).collect();
        let tensor = AprF64Tensor::new("max_grid", vec![256, 256], values).expect("max grid");
        assert_eq!(tensor.element_count(), Some(MAX_ELEMENTS));
        let wire = tensor.encode().expect("encode max grid");
        assert!(wire.len() <= MAX_WIRE_BYTES);
        let decoded = AprF64Tensor::decode(&wire).expect("decode max grid");
        assert!(tensor.bit_eq(&decoded));
    }

    #[test]
    fn decode_rejects_wire_name_len_and_rank_and_zero_dim_and_cap() {
        // Too short (empty)
        assert!(matches!(
            AprF64Tensor::decode(&[]),
            Err(CodecError::TruncatedInput { .. })
        ));

        // name_len == 0
        let mut frame = vec![0u8; 32];
        frame[0..4].copy_from_slice(&MAGIC);
        frame[4..6].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        frame[6..8].copy_from_slice(&EXPECTED_FLAGS.to_le_bytes());
        frame[8..10].copy_from_slice(&0u16.to_le_bytes());
        assert!(matches!(
            AprF64Tensor::decode(&frame),
            Err(CodecError::InvalidName(_))
        ));

        // name_len == 129
        frame[8..10].copy_from_slice(&129u16.to_le_bytes());
        assert!(matches!(
            AprF64Tensor::decode(&frame),
            Err(CodecError::InvalidName(_))
        ));

        // rank == 0
        let mut bad_rank = Vec::new();
        bad_rank.extend_from_slice(&MAGIC);
        bad_rank.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        bad_rank.extend_from_slice(&EXPECTED_FLAGS.to_le_bytes());
        bad_rank.extend_from_slice(&1u16.to_le_bytes());
        bad_rank.push(b'a');
        bad_rank.push(0u8);
        bad_rank.extend_from_slice(&[0u8; 20]);
        assert_eq!(
            AprF64Tensor::decode(&bad_rank).unwrap_err(),
            CodecError::InvalidRank(0)
        );

        // rank == 5
        bad_rank[11] = 5;
        assert_eq!(
            AprF64Tensor::decode(&bad_rank).unwrap_err(),
            CodecError::InvalidRank(5)
        );

        // wire shape exceeding MAX_ELEMENTS without allocating
        let mut too_many = Vec::new();
        too_many.extend_from_slice(&MAGIC);
        too_many.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        too_many.extend_from_slice(&EXPECTED_FLAGS.to_le_bytes());
        too_many.extend_from_slice(&1u16.to_le_bytes());
        too_many.push(b'a');
        too_many.push(2u8);
        too_many.extend_from_slice(&256u64.to_le_bytes());
        too_many.extend_from_slice(&257u64.to_le_bytes());
        too_many.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            AprF64Tensor::decode(&too_many).unwrap_err(),
            CodecError::TooManyElements {
                count: 65_792,
                max: MAX_ELEMENTS,
            }
        );
    }

    #[test]
    fn round_trip_preserves_every_special_f64_bit_pattern() {
        let tensor = golden_fixtures().remove(0);
        let bytes = tensor.encode().expect("encode special_f64_bits");
        let decoded = AprF64Tensor::decode(&bytes).expect("decode special_f64_bits");
        assert!(tensor.bit_eq(&decoded));
        // Explicitly check +0.0 vs -0.0 and distinct NaN payloads.
        assert_eq!(decoded.values[0].to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(decoded.values[1].to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(decoded.values[12].to_bits(), 0x7FF8_0000_0000_0000);
        assert_eq!(decoded.values[13].to_bits(), 0x7FF8_1234_5678_9ABC);
        assert_eq!(decoded.values[14].to_bits(), 0xFFF8_DEAD_BEEF_CAFE);
    }

    #[test]
    fn rejects_bad_magic_version_and_flags() {
        let base = golden_fixtures().remove(1).encode().expect("encode");

        let mut bad_magic = base.clone();
        bad_magic[0] = b'X';
        assert_eq!(
            AprF64Tensor::decode(&bad_magic).unwrap_err(),
            CodecError::InvalidMagic(*b"XPR2")
        );

        let mut bad_ver = base.clone();
        bad_ver[4..6].copy_from_slice(&3u16.to_le_bytes());
        assert_eq!(
            AprF64Tensor::decode(&bad_ver).unwrap_err(),
            CodecError::UnsupportedVersion(3)
        );

        let mut bad_flags = base;
        bad_flags[6..8].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(
            AprF64Tensor::decode(&bad_flags).unwrap_err(),
            CodecError::UnsupportedFlags(1)
        );
    }

    #[test]
    fn rejects_corrupt_crc32_and_trailing_garbage_and_truncation() {
        let base = golden_fixtures().remove(1).encode().expect("encode");

        let mut bad_crc = base.clone();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 0x01;
        assert!(matches!(
            AprF64Tensor::decode(&bad_crc),
            Err(CodecError::CrcMismatch { .. })
        ));

        let mut trailing = base.clone();
        trailing.push(0xAA);
        assert_eq!(
            AprF64Tensor::decode(&trailing).unwrap_err(),
            CodecError::TrailingBytes {
                expected: base.len(),
                actual: base.len() + 1,
            }
        );

        let truncated = &base[..base.len() - 1];
        assert_eq!(
            AprF64Tensor::decode(truncated).unwrap_err(),
            CodecError::TruncatedInput {
                expected: base.len(),
                actual: base.len() - 1,
            }
        );
    }

    #[test]
    fn rejects_invalid_names() {
        // Empty
        assert!(matches!(
            AprF64Tensor::new("", vec![1], vec![1.0]),
            Err(CodecError::InvalidName(_))
        ));
        // Leading digit
        assert!(matches!(
            AprF64Tensor::new("9tensor", vec![1], vec![1.0]),
            Err(CodecError::InvalidName(_))
        ));
        // Control char
        assert!(matches!(
            AprF64Tensor::new("bad\nname", vec![1], vec![1.0]),
            Err(CodecError::InvalidName(_))
        ));
        // Non-ASCII / Unicode Bidi RLO (U+202E)
        let bidi = "ok\u{202E}evil".to_string();
        assert!(matches!(
            AprF64Tensor::new(bidi, vec![1], vec![1.0]),
            Err(CodecError::InvalidName(_))
        ));
        // Over 128 bytes
        let long_name = "a".repeat(MAX_NAME_LEN + 1);
        assert!(matches!(
            AprF64Tensor::new(long_name, vec![1], vec![1.0]),
            Err(CodecError::InvalidName(_))
        ));
        // Exactly 128 bytes is accepted
        let max_name = "a".repeat(MAX_NAME_LEN);
        let t = AprF64Tensor::new(max_name, vec![1], vec![42.0]).expect("128-byte name ok");
        let wire = t.encode().expect("encode max name");
        let back = AprF64Tensor::decode(&wire).expect("decode max name");
        assert!(t.bit_eq(&back));
    }

    #[test]
    fn rejects_invalid_rank_zero_dim_overflow_and_element_cap() {
        assert_eq!(
            AprF64Tensor::new("empty_rank", vec![], vec![]).unwrap_err(),
            CodecError::InvalidRank(0)
        );
        assert_eq!(
            AprF64Tensor::new("rank5", vec![1, 1, 1, 1, 1], vec![0.0]).unwrap_err(),
            CodecError::InvalidRank(5)
        );
        assert_eq!(
            AprF64Tensor::new("zero_dim", vec![2, 0], vec![]).unwrap_err(),
            CodecError::ZeroDimension { axis: 1 }
        );
        assert_eq!(
            checked_shape_elements(&[usize::MAX, 2]),
            Err(CodecError::ShapeOverflow)
        );
        assert_eq!(
            checked_shape_elements(&[256, 257]),
            Err(CodecError::TooManyElements {
                count: 65_792,
                max: MAX_ELEMENTS,
            })
        );
    }

    #[test]
    fn decode_rejects_wire_overflow_shape_before_allocation() {
        // Craft a minimal frame claiming shape [u64::MAX, 2] without allocating a huge buffer.
        let mut frame = Vec::new();
        frame.extend_from_slice(&MAGIC);
        frame.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        frame.extend_from_slice(&EXPECTED_FLAGS.to_le_bytes());
        frame.extend_from_slice(&1u16.to_le_bytes());
        frame.push(b'x');
        frame.push(2u8); // rank 2
        frame.extend_from_slice(&u64::MAX.to_le_bytes());
        frame.extend_from_slice(&2u64.to_le_bytes());
        frame.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            AprF64Tensor::decode(&frame).unwrap_err(),
            CodecError::ShapeOverflow
        );
    }

    #[test]
    fn decode_rejects_oversized_wire_buffer() {
        let oversized = vec![0u8; MAX_WIRE_BYTES + 1];
        assert_eq!(
            AprF64Tensor::decode(&oversized).unwrap_err(),
            CodecError::WireSizeExceeded {
                actual: MAX_WIRE_BYTES + 1,
                max: MAX_WIRE_BYTES,
            }
        );
    }

    #[test]
    fn encode_rejects_payload_length_mismatch() {
        let bad = AprF64Tensor {
            name: String::from("mismatch"),
            shape: vec![2, 2],
            values: vec![1.0, 2.0, 3.0],
        };
        assert_eq!(
            bad.encode(),
            Err(CodecError::PayloadLengthMismatch {
                expected: 4,
                actual: 3,
            })
        );
    }

    #[test]
    fn decode_rejects_invalid_utf8_name_in_wire_bytes() {
        let mut frame = Vec::new();
        frame.extend_from_slice(&MAGIC);
        frame.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        frame.extend_from_slice(&EXPECTED_FLAGS.to_le_bytes());
        frame.extend_from_slice(&2u16.to_le_bytes());
        frame.extend_from_slice(&[0xFF, 0xFE]); // invalid UTF-8
        frame.push(1u8);
        frame.extend_from_slice(&1u64.to_le_bytes());
        frame.extend_from_slice(&0u64.to_le_bytes());
        frame.extend_from_slice(&0u32.to_le_bytes());
        assert!(matches!(
            AprF64Tensor::decode(&frame),
            Err(CodecError::InvalidName(_))
        ));
    }
}
