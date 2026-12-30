//! Exact IEEE-754 binary16 (`f16`) to binary32 (`f32`) decoder.
//!
//! Pure safe Rust implementation handling normal values, subnormals,
//! signed zeros, infinities, and quiet/signaling NaNs without `unsafe`.

/// Decodes an IEEE-754 binary16 bit pattern into an exact `f32`.
///
/// Every finite binary16 value is exactly representable in binary32.
/// Signaling NaNs are quietened in accordance with IEEE-754-2008 format
/// conversion while preserving sign and payload bits.
#[must_use]
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1f);
    let frac = u32::from(bits & 0x03ff);

    let f32_bits = if exp == 0 {
        if frac == 0 {
            // Signed zero (+0.0 or -0.0).
            sign
        } else {
            // Subnormal binary16: value = (-1)^sign * frac * 2^(-24).
            // Normalize so the implicit leading 1 sits at bit 10 (leading_zeros == 21).
            let shift = frac.leading_zeros() - 21;
            let f32_exp = 113 - shift;
            let f32_frac = ((frac << shift) & 0x03ff) << 13;
            sign | (f32_exp << 23) | f32_frac
        }
    } else if exp == 0x1f {
        if frac == 0 {
            // +Inf or -Inf.
            sign | 0x7f80_0000
        } else {
            // Quiet NaN with preserved sign and shifted payload.
            sign | 0x7fc0_0000 | (frac << 13)
        }
    } else {
        // Normal binary16: re-bias exponent from 15 to 127 (+112).
        let f32_exp = exp + 112;
        let f32_frac = frac << 13;
        sign | (f32_exp << 23) | f32_frac
    };

    f32::from_bits(f32_bits)
}

/// Decodes a little-endian 2-byte IEEE-754 binary16 value into `f32`.
#[must_use]
pub fn f16_from_le_bytes(bytes: [u8; 2]) -> f32 {
    f16_to_f32(u16::from_le_bytes(bytes))
}
