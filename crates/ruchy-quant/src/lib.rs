//! Zero-dependency quantization block layouts, index-bound checks, and
//! reference dequantization / dot-product kernels for Ruchy.
//!
//! Covers GGML / Nagi-v3 `Q4_0`, `Q4K`, `Q6K`, and `Q8_0` layouts with
//! checked arithmetic and fail-closed validation.

#![forbid(unsafe_code)]

mod f16;
mod format;
mod kernels;

pub use f16::{f16_from_le_bytes, f16_to_f32};
pub use format::{
    verify_buffer_scales, verify_subblock_index_bounds, BlockBounds, QuantError, QuantFormat,
    Q4K_BLOCK_BYTES, Q4K_BLOCK_ELEMS, Q4K_SUBBLOCKS, Q4_0_BLOCK_BYTES, Q4_0_BLOCK_ELEMS,
    Q6K_BLOCK_BYTES, Q6K_BLOCK_ELEMS, Q6K_SUBBLOCKS, Q8_0_BLOCK_BYTES, Q8_0_BLOCK_ELEMS,
};
pub use kernels::{dequant_q4_0_block, dequant_q8_0_block, dot_q4_0_f32, dot_q8_0_f32};

#[cfg(test)]
mod tests {
    use super::*;

    // ---- IEEE-754 binary16 edge cases ----

    #[test]
    fn f16_signed_zeros_and_ones() {
        let pos_zero = f16_to_f32(0x0000);
        assert_eq!(pos_zero.to_bits(), 0x0000_0000);
        assert!(pos_zero.is_sign_positive());

        let neg_zero = f16_to_f32(0x8000);
        assert_eq!(neg_zero.to_bits(), 0x8000_0000);
        assert!(neg_zero.is_sign_negative());

        assert_eq!(f16_to_f32(0x3c00), 1.0_f32);
        assert_eq!(f16_to_f32(0xbc00), -1.0_f32);
        assert_eq!(f16_to_f32(0x3800), 0.5_f32);
        assert_eq!(f16_to_f32(0x4000), 2.0_f32);
        assert_eq!(f16_from_le_bytes(0x3c00_u16.to_le_bytes()), 1.0_f32);
    }

    #[test]
    fn f16_subnormals_and_normals_exact() {
        // Minimum positive subnormal: 2^-24
        let min_sub = f16_to_f32(0x0001);
        assert_eq!(min_sub, 2.0_f32.powi(-24));
        assert_eq!(f16_to_f32(0x8001), -2.0_f32.powi(-24));

        // Maximum subnormal: 1023 * 2^-24
        let max_sub = f16_to_f32(0x03ff);
        assert_eq!(max_sub, 1023.0_f32 * 2.0_f32.powi(-24));

        // Minimum positive normal: 2^-14
        let min_norm = f16_to_f32(0x0400);
        assert_eq!(min_norm, 2.0_f32.powi(-14));

        // Maximum finite normal: 65504.0
        assert_eq!(f16_to_f32(0x7bff), 65_504.0_f32);
        assert_eq!(f16_to_f32(0xfbff), -65_504.0_f32);

        // Exhaustive check of all 1023 positive subnormals against 2^-24 * k.
        for frac in 1_u16..=0x03ff {
            let decoded = f16_to_f32(frac);
            let expected = f32::from(frac) * 2.0_f32.powi(-24);
            assert_eq!(
                decoded.to_bits(),
                expected.to_bits(),
                "subnormal mismatch at 0x{frac:04x}"
            );
        }
    }

    #[test]
    fn f16_infinities_and_nans() {
        let pos_inf = f16_to_f32(0x7c00);
        assert!(pos_inf.is_infinite() && pos_inf.is_sign_positive());
        assert_eq!(pos_inf.to_bits(), 0x7f80_0000);

        let neg_inf = f16_to_f32(0xfc00);
        assert!(neg_inf.is_infinite() && neg_inf.is_sign_negative());
        assert_eq!(neg_inf.to_bits(), 0xff80_0000);

        // Canonical qNaN, quietened sNaN with payload, negative qNaN, negative sNaN.
        let qnan = f16_to_f32(0x7e00);
        assert!(qnan.is_nan());
        assert_eq!(qnan.to_bits(), 0x7fc0_0000);

        let snan = f16_to_f32(0x7c01);
        assert!(snan.is_nan());
        assert_eq!(snan.to_bits(), 0x7fc0_2000);

        let neg_qnan = f16_to_f32(0xfe00);
        assert!(neg_qnan.is_nan());
        assert_eq!(neg_qnan.to_bits(), 0xffc0_0000);

        let neg_snan = f16_to_f32(0xfdff);
        assert!(neg_snan.is_nan());
        assert_eq!(neg_snan.to_bits(), 0xffff_e000);
    }

    // ---- Layout & offset bounds ----

    #[test]
    fn format_geometries_match_ggml_nagi_v3() {
        assert_eq!(QuantFormat::Q4_0.block_elems(), 32);
        assert_eq!(QuantFormat::Q4_0.block_bytes(), 18);
        assert_eq!(QuantFormat::Q4_0.subblock_count(), 1);
        assert_eq!(QuantFormat::Q4_0.subblock_elems(), 32);

        assert_eq!(QuantFormat::Q4K.block_elems(), 256);
        assert_eq!(QuantFormat::Q4K.block_bytes(), 144);
        assert_eq!(QuantFormat::Q4K.subblock_count(), 8);
        assert_eq!(QuantFormat::Q4K.subblock_elems(), 32);

        assert_eq!(QuantFormat::Q6K.block_elems(), 256);
        assert_eq!(QuantFormat::Q6K.block_bytes(), 210);
        assert_eq!(QuantFormat::Q6K.subblock_count(), 16);
        assert_eq!(QuantFormat::Q6K.subblock_elems(), 16);

        assert_eq!(QuantFormat::Q8_0.block_elems(), 32);
        assert_eq!(QuantFormat::Q8_0.block_bytes(), 34);
        assert_eq!(QuantFormat::Q8_0.subblock_count(), 1);
        assert_eq!(QuantFormat::Q8_0.subblock_elems(), 32);
    }

    #[test]
    fn checked_byte_len_and_elem_offset_valid_and_rejected() {
        for fmt in [
            QuantFormat::Q4_0,
            QuantFormat::Q4K,
            QuantFormat::Q6K,
            QuantFormat::Q8_0,
        ] {
            let be = fmt.block_elems();
            let bb = fmt.block_bytes();
            assert_eq!(fmt.checked_byte_len(0), Ok(0));
            assert_eq!(fmt.checked_byte_len(be), Ok(bb));
            assert_eq!(fmt.checked_byte_len(be * 4), Ok(bb * 4));

            // Non-multiple element count rejected.
            assert_eq!(
                fmt.checked_byte_len(be + 1),
                Err(QuantError::UnalignedElemCount {
                    format: fmt,
                    elems: be + 1,
                    block_elems: be,
                })
            );

            // Valid lane offsets.
            assert_eq!(fmt.checked_elem_offset(0, 0), Ok(0));
            assert_eq!(fmt.checked_elem_offset(3, be - 1), Ok(3 * be + (be - 1)));
            assert_eq!(fmt.checked_block_byte_offset(3), Ok(3 * bb));

            // Out-of-bounds lane rejected.
            assert_eq!(
                fmt.checked_elem_offset(0, be),
                Err(QuantError::LaneOutOfBounds {
                    format: fmt,
                    lane: be,
                    block_elems: be,
                })
            );

            // Sub-block ranges.
            let last_sub = fmt.subblock_count() - 1;
            let sub_elems = fmt.subblock_elems();
            assert_eq!(
                fmt.checked_subblock_elem_range(2, last_sub),
                Ok((2 * be + last_sub * sub_elems, 3 * be))
            );
            assert_eq!(
                fmt.checked_subblock_elem_range(0, fmt.subblock_count()),
                Err(QuantError::SubblockOutOfBounds {
                    format: fmt,
                    subblock_idx: fmt.subblock_count(),
                    subblock_count: fmt.subblock_count(),
                })
            );
        }
    }

    #[test]
    fn overflow_rejection_for_usize_max() {
        for fmt in [
            QuantFormat::Q4_0,
            QuantFormat::Q4K,
            QuantFormat::Q6K,
            QuantFormat::Q8_0,
        ] {
            // Maximum aligned element count for Q8_0 overflows byte_len since block_bytes > block_elems.
            // For all formats, block_idx = usize::MAX overflows elem_offset, block_byte_offset, and bounds.
            assert_eq!(
                fmt.checked_elem_offset(usize::MAX, 0),
                Err(QuantError::ArithmeticOverflow)
            );
            assert_eq!(
                fmt.checked_block_byte_offset(usize::MAX),
                Err(QuantError::ArithmeticOverflow)
            );
            assert_eq!(
                verify_subblock_index_bounds(fmt, usize::MAX, usize::MAX),
                Err(QuantError::ArithmeticOverflow)
            );
            // Exact max valid block index and next block overflow.
            let max_blocks = usize::MAX / fmt.block_elems();
            assert_eq!(
                fmt.checked_elem_offset(max_blocks, fmt.block_elems() - 1),
                Ok(max_blocks * fmt.block_elems() + (fmt.block_elems() - 1))
            );
            assert_eq!(
                fmt.checked_elem_offset(max_blocks + 1, 0),
                Err(QuantError::ArithmeticOverflow)
            );

            // Sub-block end-offset addition overflow (start + sub_elems == usize::MAX + 1).
            assert_eq!(
                fmt.checked_subblock_elem_range(max_blocks, fmt.subblock_count() - 1),
                Err(QuantError::ArithmeticOverflow)
            );

            // total_elems overflow in verify_subblock_index_bounds even when
            // required_bytes does not overflow (Q4_0, Q4K, Q6K have block_elems > block_bytes).
            assert_eq!(
                verify_subblock_index_bounds(fmt, max_blocks + 1, usize::MAX),
                Err(QuantError::ArithmeticOverflow)
            );
        }

        // Q8_0 has block_bytes (34) > block_elems (32), so huge aligned elems overflows byte_len.
        let huge_aligned = (usize::MAX / Q8_0_BLOCK_ELEMS) * Q8_0_BLOCK_ELEMS;
        assert_eq!(
            QuantFormat::Q8_0.checked_byte_len(huge_aligned),
            Err(QuantError::ArithmeticOverflow)
        );
    }

    #[test]
    fn verify_subblock_index_bounds_rejects_truncation_and_unaligned() {
        for fmt in [
            QuantFormat::Q4_0,
            QuantFormat::Q4K,
            QuantFormat::Q6K,
            QuantFormat::Q8_0,
        ] {
            let bb = fmt.block_bytes();
            let bounds = verify_subblock_index_bounds(fmt, 3, 3 * bb).expect("exact bounds");
            assert_eq!(bounds.num_blocks, 3);
            assert_eq!(bounds.total_elems, 3 * fmt.block_elems());
            assert_eq!(bounds.total_subblocks, 3 * fmt.subblock_count());
            assert_eq!(bounds.required_bytes, 3 * bb);

            // Truncated by 1 byte.
            assert_eq!(
                verify_subblock_index_bounds(fmt, 3, 3 * bb - 1),
                Err(QuantError::TruncatedBuffer {
                    format: fmt,
                    expected_bytes: 3 * bb,
                    actual_bytes: 3 * bb - 1,
                })
            );

            // Aligned prefix buffer (byte_len > required_bytes, multiple of block_bytes) accepted.
            let prefix = verify_subblock_index_bounds(fmt, 2, 3 * bb).expect("aligned prefix");
            assert_eq!(prefix.num_blocks, 2);
            assert_eq!(prefix.required_bytes, 2 * bb);

            // Trailing unaligned byte beyond required_bytes.
            assert_eq!(
                verify_subblock_index_bounds(fmt, 3, 3 * bb + 1),
                Err(QuantError::UnalignedByteLength {
                    format: fmt,
                    byte_len: 3 * bb + 1,
                    block_bytes: bb,
                })
            );
        }
    }

    #[test]
    fn verify_buffer_scales_rejects_non_finite_and_unaligned() {
        // Q4_0 with +Inf scale
        let mut q4 = vec![0u8; Q4_0_BLOCK_BYTES * 2];
        q4[0..2].copy_from_slice(&0x3c00_u16.to_le_bytes()); // block 0: 1.0
        q4[Q4_0_BLOCK_BYTES..Q4_0_BLOCK_BYTES + 2].copy_from_slice(&0x7c00_u16.to_le_bytes());
        assert_eq!(
            verify_buffer_scales(QuantFormat::Q4_0, &q4),
            Err(QuantError::NonFiniteScale {
                block_idx: 1,
                bits: 0x7c00,
            })
        );

        // Q4K with NaN d (bytes 0..2)
        let mut q4k = vec![0u8; Q4K_BLOCK_BYTES];
        q4k[0..2].copy_from_slice(&0x7c01_u16.to_le_bytes()); // signaling NaN
        q4k[2..4].copy_from_slice(&0x3c00_u16.to_le_bytes());
        assert_eq!(
            verify_buffer_scales(QuantFormat::Q4K, &q4k),
            Err(QuantError::NonFiniteScale {
                block_idx: 0,
                bits: 0x7c01,
            })
        );

        // Q4K with NaN dmin (bytes 2..4)
        q4k[0..2].copy_from_slice(&0x3c00_u16.to_le_bytes());
        q4k[2..4].copy_from_slice(&0x7e00_u16.to_le_bytes());
        assert_eq!(
            verify_buffer_scales(QuantFormat::Q4K, &q4k),
            Err(QuantError::NonFiniteScale {
                block_idx: 0,
                bits: 0x7e00,
            })
        );

        // Q6K with -Inf d at offset 208..210
        let mut q6k = vec![0u8; Q6K_BLOCK_BYTES];
        q6k[208..210].copy_from_slice(&0xfc00_u16.to_le_bytes());
        assert_eq!(
            verify_buffer_scales(QuantFormat::Q6K, &q6k),
            Err(QuantError::NonFiniteScale {
                block_idx: 0,
                bits: 0xfc00,
            })
        );

        // Valid Q6K buffer
        q6k[208..210].copy_from_slice(&0x3800_u16.to_le_bytes());
        assert_eq!(verify_buffer_scales(QuantFormat::Q6K, &q6k), Ok(1));

        // Unaligned buffer rejected
        assert_eq!(
            verify_buffer_scales(QuantFormat::Q8_0, &[0u8; 33]),
            Err(QuantError::UnalignedByteLength {
                format: QuantFormat::Q8_0,
                byte_len: 33,
                block_bytes: Q8_0_BLOCK_BYTES,
            })
        );
    }

    // ---- Reference dequant and dot kernels ----

    fn make_q4_0_block(scale_bits: u16, nibbles: &[u8; 32]) -> [u8; Q4_0_BLOCK_BYTES] {
        let mut block = [0u8; Q4_0_BLOCK_BYTES];
        block[0..2].copy_from_slice(&scale_bits.to_le_bytes());
        for j in 0..16 {
            let lo = nibbles[j] & 0x0f;
            let hi = nibbles[j + 16] & 0x0f;
            block[2 + j] = lo | (hi << 4);
        }
        block
    }

    fn make_q8_0_block(scale_bits: u16, qs: &[i8; 32]) -> [u8; Q8_0_BLOCK_BYTES] {
        let mut block = [0u8; Q8_0_BLOCK_BYTES];
        block[0..2].copy_from_slice(&scale_bits.to_le_bytes());
        for (j, &q) in qs.iter().enumerate() {
            block[2 + j] = q as u8;
        }
        block
    }

    #[test]
    fn q4_0_raw_asymmetric_ggml_byte_fixture() {
        // Raw GGML block_q4_0: scale = 1.0 (0x3c00 LE), strictly asymmetric nibble pairs.
        let mut raw = [0u8; Q4_0_BLOCK_BYTES];
        raw[0] = 0x00;
        raw[1] = 0x3c;
        raw[2] = 0xf0; // low=0 -> -8.0 at idx 0; high=15 -> 7.0 at idx 16
        raw[3] = 0x1e; // low=14 -> 6.0 at idx 1; high=1 -> -7.0 at idx 17
        for byte in &mut raw[4..Q4_0_BLOCK_BYTES] {
            *byte = 0x98; // low=8 -> 0.0; high=9 -> 1.0
        }

        let mut dec = [0.0_f32; 32];
        dequant_q4_0_block(&raw, &mut dec).expect("dequant raw fixture");
        assert_eq!(dec[0], -8.0_f32);
        assert_eq!(dec[16], 7.0_f32);
        assert_eq!(dec[1], 6.0_f32);
        assert_eq!(dec[17], -7.0_f32);
        assert_eq!(dec[2], 0.0_f32);
        assert_eq!(dec[18], 1.0_f32);

        // One-hot dot checks fail immediately if low/high nibbles are swapped.
        let mut rhs_lo = [0.0_f32; 32];
        rhs_lo[0] = 1.0;
        assert_eq!(dot_q4_0_f32(&raw, &rhs_lo), Ok(-8.0_f32));

        let mut rhs_hi = [0.0_f32; 32];
        rhs_hi[16] = 1.0;
        assert_eq!(dot_q4_0_f32(&raw, &rhs_hi), Ok(7.0_f32));
    }

    #[test]
    fn q4_0_dequant_and_dot_exact_agreement() {
        // Strictly asymmetric nibbles: lo != hi on every lane 0..16.
        let nib0: [u8; 32] = std::array::from_fn(|i| {
            if i < 16 {
                i as u8
            } else {
                (((i - 16) + 5) & 0x0f) as u8
            }
        });
        let nib1: [u8; 32] = std::array::from_fn(|i| {
            if i < 16 {
                (15 - i) as u8
            } else {
                (((i - 16) ^ 0x0a) & 0x0f) as u8
            }
        });
        for j in 0..16 {
            assert_ne!(nib0[j], nib0[j + 16]);
            assert_ne!(nib1[j], nib1[j + 16]);
        }

        // Scale 0.5 (0x3800) and -0.25 (0xb400)
        let b0 = make_q4_0_block(0x3800, &nib0);
        let b1 = make_q4_0_block(0xb400, &nib1);

        let mut dec0 = [0.0_f32; 32];
        let mut dec1 = [0.0_f32; 32];
        dequant_q4_0_block(&b0, &mut dec0).expect("dequant b0");
        dequant_q4_0_block(&b1, &mut dec1).expect("dequant b1");

        // Spot-check GGML split-half mapping with asymmetric low/high values:
        // idx 0: nibble 0 -> -8 * 0.5 = -4.0; idx 16: nibble 5 -> -3 * 0.5 = -1.5.
        assert_eq!(dec0[0], -4.0_f32);
        assert_eq!(dec0[8], 0.0_f32);
        assert_eq!(dec0[15], 3.5_f32);
        assert_eq!(dec0[16], -1.5_f32);

        let mut blocks = Vec::with_capacity(Q4_0_BLOCK_BYTES * 2);
        blocks.extend_from_slice(&b0);
        blocks.extend_from_slice(&b1);

        let rhs: Vec<f32> = (0..64).map(|i| (i as f32 - 31.5) * 0.125).collect();
        let dot = dot_q4_0_f32(&blocks, &rhs).expect("dot_q4_0_f32");

        let mut ref_dot = 0.0_f32;
        for (x, y) in dec0.iter().chain(dec1.iter()).zip(rhs.iter()) {
            ref_dot += (*x) * (*y);
        }
        assert_eq!(dot.to_bits(), ref_dot.to_bits());
    }

    #[test]
    fn q8_0_dequant_and_dot_exact_agreement() {
        let mut qs0: [i8; 32] = std::array::from_fn(|i| ((i as i16) * 4 - 64) as i8);
        qs0[31] = i8::MIN; // 0x80 (-128) edge case
        let qs1: [i8; 32] = std::array::from_fn(|i| (127_i16 - (i as i16) * 8) as i8);
        // Scale 0.0625 (0x2c00) and 1.5 (0x3e00)
        let b0 = make_q8_0_block(0x2c00, &qs0);
        let b1 = make_q8_0_block(0x3e00, &qs1);

        let mut dec0 = [0.0_f32; 32];
        let mut dec1 = [0.0_f32; 32];
        dequant_q8_0_block(&b0, &mut dec0).expect("dequant b0");
        dequant_q8_0_block(&b1, &mut dec1).expect("dequant b1");

        assert_eq!(dec0[0], -64.0_f32 * 0.0625_f32);
        assert_eq!(dec0[31], -128.0_f32 * 0.0625_f32);
        assert_eq!(dec1[0], 127.0_f32 * 1.5_f32);

        let mut blocks = Vec::with_capacity(Q8_0_BLOCK_BYTES * 2);
        blocks.extend_from_slice(&b0);
        blocks.extend_from_slice(&b1);

        let rhs: Vec<f32> = (0..64).map(|i| ((i as f32) * 0.375) - 10.0).collect();
        let dot = dot_q8_0_f32(&blocks, &rhs).expect("dot_q8_0_f32");

        let mut ref_dot = 0.0_f32;
        for (x, y) in dec0.iter().chain(dec1.iter()).zip(rhs.iter()) {
            ref_dot += (*x) * (*y);
        }
        assert_eq!(dot.to_bits(), ref_dot.to_bits());
    }

    #[test]
    fn kernels_fail_closed_on_truncation_mismatch_and_non_finite_scale() {
        let mut out = [0.0_f32; 32];

        // Truncated and over-long single block slices.
        assert_eq!(
            dequant_q4_0_block(&[0u8; 17], &mut out),
            Err(QuantError::InvalidBlockLength {
                format: QuantFormat::Q4_0,
                expected: Q4_0_BLOCK_BYTES,
                actual: 17,
            })
        );
        assert_eq!(
            dequant_q4_0_block(&[0u8; 19], &mut out),
            Err(QuantError::InvalidBlockLength {
                format: QuantFormat::Q4_0,
                expected: Q4_0_BLOCK_BYTES,
                actual: 19,
            })
        );
        assert_eq!(
            dequant_q8_0_block(&[0u8; 33], &mut out),
            Err(QuantError::InvalidBlockLength {
                format: QuantFormat::Q8_0,
                expected: Q8_0_BLOCK_BYTES,
                actual: 33,
            })
        );
        assert_eq!(
            dequant_q8_0_block(&[0u8; 35], &mut out),
            Err(QuantError::InvalidBlockLength {
                format: QuantFormat::Q8_0,
                expected: Q8_0_BLOCK_BYTES,
                actual: 35,
            })
        );

        // Non-finite scales (+Inf, -Inf, qNaN, +sNaN, -sNaN).
        for bad_bits in [0x7c00_u16, 0xfc00_u16, 0x7e00_u16, 0x7c01_u16, 0xfc01_u16] {
            let b4 = make_q4_0_block(bad_bits, &[0; 32]);
            assert_eq!(
                dequant_q4_0_block(&b4, &mut out),
                Err(QuantError::NonFiniteScale {
                    block_idx: 0,
                    bits: bad_bits,
                })
            );
            assert_eq!(
                dot_q4_0_f32(&b4, &[1.0_f32; 32]),
                Err(QuantError::NonFiniteScale {
                    block_idx: 0,
                    bits: bad_bits,
                })
            );

            // Non-finite scale at block_idx > 0 in dot_q4_0_f32.
            let mut two_q4 = Vec::with_capacity(Q4_0_BLOCK_BYTES * 2);
            two_q4.extend_from_slice(&make_q4_0_block(0x3c00, &[8; 32]));
            two_q4.extend_from_slice(&b4);
            assert_eq!(
                dot_q4_0_f32(&two_q4, &[1.0_f32; 64]),
                Err(QuantError::NonFiniteScale {
                    block_idx: 1,
                    bits: bad_bits,
                })
            );

            let b8 = make_q8_0_block(bad_bits, &[0; 32]);
            assert_eq!(
                dequant_q8_0_block(&b8, &mut out),
                Err(QuantError::NonFiniteScale {
                    block_idx: 0,
                    bits: bad_bits,
                })
            );
            assert_eq!(
                dot_q8_0_f32(&b8, &[1.0_f32; 32]),
                Err(QuantError::NonFiniteScale {
                    block_idx: 0,
                    bits: bad_bits,
                })
            );

            // Non-finite scale at block_idx > 0 in dot_q8_0_f32.
            let mut two_q8 = Vec::with_capacity(Q8_0_BLOCK_BYTES * 2);
            two_q8.extend_from_slice(&make_q8_0_block(0x3c00, &[0; 32]));
            two_q8.extend_from_slice(&b8);
            assert_eq!(
                dot_q8_0_f32(&two_q8, &[1.0_f32; 64]),
                Err(QuantError::NonFiniteScale {
                    block_idx: 1,
                    bits: bad_bits,
                })
            );
        }

        // Truncated and over-long dot buffers.
        assert_eq!(
            dot_q4_0_f32(&[0u8; 17], &[1.0_f32; 32]),
            Err(QuantError::TruncatedBuffer {
                format: QuantFormat::Q4_0,
                expected_bytes: Q4_0_BLOCK_BYTES,
                actual_bytes: 17,
            })
        );
        assert_eq!(
            dot_q4_0_f32(&[0u8; 36], &[1.0_f32; 32]),
            Err(QuantError::BufferLengthMismatch {
                format: QuantFormat::Q4_0,
                expected_bytes: Q4_0_BLOCK_BYTES,
                actual_bytes: 36,
            })
        );
        assert_eq!(
            dot_q8_0_f32(&[0u8; 33], &[1.0_f32; 32]),
            Err(QuantError::TruncatedBuffer {
                format: QuantFormat::Q8_0,
                expected_bytes: Q8_0_BLOCK_BYTES,
                actual_bytes: 33,
            })
        );
        assert_eq!(
            dot_q8_0_f32(&[0u8; 68], &[1.0_f32; 32]),
            Err(QuantError::BufferLengthMismatch {
                format: QuantFormat::Q8_0,
                expected_bytes: Q8_0_BLOCK_BYTES,
                actual_bytes: 68,
            })
        );

        // Non-multiple rhs length rejected.
        assert_eq!(
            dot_q4_0_f32(&[0u8; 18], &[1.0_f32; 31]),
            Err(QuantError::UnalignedElemCount {
                format: QuantFormat::Q4_0,
                elems: 31,
                block_elems: Q4_0_BLOCK_ELEMS,
            })
        );
        assert_eq!(
            dot_q8_0_f32(&[0u8; 34], &[1.0_f32; 33]),
            Err(QuantError::UnalignedElemCount {
                format: QuantFormat::Q8_0,
                elems: 33,
                block_elems: Q8_0_BLOCK_ELEMS,
            })
        );

        // Empty slices succeed with 0.0.
        assert_eq!(dot_q4_0_f32(&[], &[]), Ok(0.0_f32));
        assert_eq!(dot_q8_0_f32(&[], &[]), Ok(0.0_f32));
    }

    #[test]
    fn dot_kernels_fail_closed_on_non_finite_activations_and_overflow() {
        let zero_q4 = make_q4_0_block(0x3c00, &[8; 32]); // all weights == 0.0
        let zero_q8 = make_q8_0_block(0x3c00, &[0; 32]); // all weights == 0.0

        for bad_val in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut rhs = [1.0_f32; 32];
            rhs[17] = bad_val;
            assert_eq!(
                dot_q4_0_f32(&zero_q4, &rhs),
                Err(QuantError::NonFiniteActivation { elem_index: 17 })
            );
            assert_eq!(
                dot_q8_0_f32(&zero_q8, &rhs),
                Err(QuantError::NonFiniteActivation { elem_index: 17 })
            );
        }

        // Finite inputs that overflow f32 accumulation: d = 2.0 (0x4000), weight = +1, rhs = f32::MAX.
        let pos_q4 = make_q4_0_block(0x4000, &[9; 32]); // (9 - 8) * 2.0 = +2.0
        let pos_q8 = make_q8_0_block(0x4000, &[1; 32]); // 1 * 2.0 = +2.0
        let huge_rhs = [f32::MAX; 32];
        assert_eq!(
            dot_q4_0_f32(&pos_q4, &huge_rhs),
            Err(QuantError::NonFiniteOutput)
        );
        assert_eq!(
            dot_q8_0_f32(&pos_q8, &huge_rhs),
            Err(QuantError::NonFiniteOutput)
        );
    }
}
