//! Frozen, zero-dependency, pure safe-Rust IEEE-754 deterministic math
//! reference suite for Ruchy (`#674` and `#441`).
//!
//! Every function uses only IEEE-754 `+`, `-`, `*`, `/`, `floor`, and safe
//! `f64::to_bits` / `f64::from_bits` bit manipulation with zero `unsafe` and
//! zero `libm` calls. This crate mirrors the exact formulas of Ruchy's
//! deterministic math runtime as an independent frozen oracle, with canonical
//! quiet-NaN normalization (`CANON_NAN_BITS`) so NaN bit patterns are also
//! architecture-independent across x86-64 and ARM64.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// Canonical quiet NaN bit pattern (`0x7ff8_0000_0000_0000`).
pub const CANON_NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// FNV-1a 64-bit offset basis.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime.
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Frozen expected FNV-1a 64-bit digest for `exp` golden vectors.
pub const EXPECTED_EXP_DIGEST: u64 = 0xbd67_68a3_3a17_517c;

/// Frozen expected FNV-1a 64-bit digest for `ln` golden vectors.
pub const EXPECTED_LN_DIGEST: u64 = 0x9ff8_0e8c_75e2_d189;

/// Frozen expected FNV-1a 64-bit digest for `sigmoid` golden vectors.
pub const EXPECTED_SIGMOID_DIGEST: u64 = 0x58b8_8ecf_dfe3_9ca2;

/// Frozen expected FNV-1a 64-bit digest for `lerp` golden vectors.
pub const EXPECTED_LERP_DIGEST: u64 = 0xa814_9514_c135_1609;

/// Frozen expected FNV-1a 64-bit digest for `smoothstep` golden vectors.
pub const EXPECTED_SMOOTHSTEP_DIGEST: u64 = 0xc9eb_2cb5_000a_6b91;

/// Frozen expected FNV-1a 64-bit digest for `tanh` golden vectors.
pub const EXPECTED_TANH_DIGEST: u64 = 0x4afd_a75d_dc20_595b;

/// Frozen expected FNV-1a 64-bit combined digest across all six functions.
pub const EXPECTED_COMBINED_DIGEST: u64 = 0xcbaf_0d21_491a_d1e3;

/// Reinterprets an IEEE-754 `f64` value as its raw 64-bit representation.
#[inline]
pub fn f64_to_bits(x: f64) -> u64 {
    x.to_bits()
}

/// Reinterprets a raw 64-bit IEEE-754 bit pattern as an `f64`.
#[inline]
pub fn f64_from_bits(bits: u64) -> f64 {
    f64::from_bits(bits)
}

/// Total logical left shift on `u64`; returns `0` when `shift >= 64`.
#[inline]
pub fn shl_u64(val: u64, shift: u32) -> u64 {
    if shift >= 64 {
        0
    } else {
        val << shift
    }
}

/// Total logical right shift on `u64`; returns `0` when `shift >= 64`.
#[inline]
pub fn shr_u64(val: u64, shift: u32) -> u64 {
    if shift >= 64 {
        0
    } else {
        val >> shift
    }
}

/// Bitwise AND mask on `u64`.
#[inline]
pub fn mask_u64(val: u64, mask: u64) -> u64 {
    val & mask
}

/// Extracts the IEEE-754 sign bit (`0` for positive, `1` for negative).
#[inline]
pub fn ieee_sign_bit(x: f64) -> u64 {
    shr_u64(f64_to_bits(x), 63)
}

/// Extracts the 11-bit IEEE-754 biased exponent (`0..=2047`).
#[inline]
pub fn ieee_biased_exponent(x: f64) -> u64 {
    mask_u64(shr_u64(f64_to_bits(x), 52), 0x7ff)
}

/// Extracts the 52-bit IEEE-754 significand (mantissa) field.
#[inline]
pub fn ieee_mantissa(x: f64) -> u64 {
    mask_u64(f64_to_bits(x), 0x000f_ffff_ffff_ffff)
}

#[inline]
fn canon_nan(x: f64) -> f64 {
    if x.is_nan() {
        f64_from_bits(CANON_NAN_BITS)
    } else {
        x
    }
}

/// Deterministic, zero-`libm`, zero-FMA IEEE-754 `exp(x)` using Cody-Waite
/// range reduction and a degree-11 Horner polynomial on `|r| <= ln(2) / 2`.
///
/// Matches Ruchy's `det_exp_f64` bit-for-bit, including saturation to `+Inf`
/// when `k = floor(x * log2(e) + 0.5) >= 1024` (`x >= ~709.436`).
#[allow(clippy::approx_constant, clippy::excessive_precision)]
pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return f64_from_bits(CANON_NAN_BITS);
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941_2 {
        return 0.0;
    }
    let kf = (x * 1.442_695_040_888_963_4 + 0.5).floor();
    let k = kf as i64;
    let r = (x - kf * 0.693_147_180_369_123_8) - kf * 1.908_214_929_270_587_7e-10;
    let mut p = 1.0 / 39_916_800.0;
    p = p * r + 1.0 / 3_628_800.0;
    p = p * r + 1.0 / 362_880.0;
    p = p * r + 1.0 / 40_320.0;
    p = p * r + 1.0 / 5_040.0;
    p = p * r + 1.0 / 720.0;
    p = p * r + 1.0 / 120.0;
    p = p * r + 1.0 / 24.0;
    p = p * r + 1.0 / 6.0;
    p = p * r + 0.5;
    p = p * r + 1.0;
    p = p * r + 1.0;
    let out = if k >= -1022 {
        p * f64_from_bits(shl_u64((k + 1023) as u64, 52))
    } else {
        (p * f64_from_bits(shl_u64((k + 1023 + 54) as u64, 52)))
            * f64_from_bits(shl_u64((1023 - 54) as u64, 52))
    };
    canon_nan(out)
}

/// Deterministic, zero-`libm`, zero-FMA IEEE-754 `ln(x)` using subnormal
/// normalization, exponent extraction, and a degree-15 odd-series Horner
/// polynomial.
///
/// Matches Ruchy's `det_ln_f64` bit-for-bit; worst-case error occurs near
/// `sqrt(2)` (`e = 0`, `~211 ULP` / `< 3.5e-14` relative error).
#[allow(clippy::approx_constant, clippy::excessive_precision)]
pub fn ln(mut x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64_from_bits(CANON_NAN_BITS);
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return f64::INFINITY;
    }
    let mut e: i64 = 0;
    let mut bits = f64_to_bits(x);
    if shr_u64(bits, 52) == 0 {
        x *= f64_from_bits(shl_u64(1023 + 54, 52));
        e -= 54;
        bits = f64_to_bits(x);
    }
    e += mask_u64(shr_u64(bits, 52), 0x7ff) as i64 - 1023;
    let mut m = f64_from_bits(mask_u64(bits, 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > 1.414_213_562_373_095_1 {
        m *= 0.5;
        e += 1;
    }
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let mut s = 1.0 / 15.0;
    s = s * t2 + 1.0 / 13.0;
    s = s * t2 + 1.0 / 11.0;
    s = s * t2 + 1.0 / 9.0;
    s = s * t2 + 1.0 / 7.0;
    s = s * t2 + 1.0 / 5.0;
    s = s * t2 + 1.0 / 3.0;
    s = s * t2 + 1.0;
    let ef = e as f64;
    let out = ef * 0.693_147_180_369_123_8 + (ef * 1.908_214_929_270_587_7e-10 + 2.0 * t * s);
    canon_nan(out)
}

/// Deterministic, zero-`libm`, zero-FMA `sigmoid(x) = 1.0 / (1.0 + exp(0.0 - x))`.
///
/// Any NaN result is normalized to [`CANON_NAN_BITS`].
#[inline]
pub fn sigmoid(x: f64) -> f64 {
    canon_nan(1.0 / (1.0 + exp(0.0 - x)))
}

/// Deterministic, zero-`libm`, zero-FMA linear interpolation `a + (b - a) * t`.
///
/// Any NaN result (including `0.0 * Inf` or payloaded/signaling NaN inputs) is
/// normalized to [`CANON_NAN_BITS`] for cross-architecture determinism.
#[inline]
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    canon_nan(a + (b - a) * t)
}

/// Deterministic IEEE-754-2019 minimum (canonical-NaN-propagating, `-0.0 < +0.0`).
#[inline]
fn det_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64_from_bits(CANON_NAN_BITS);
    }
    if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

/// Deterministic IEEE-754-2019 maximum (canonical-NaN-propagating, `+0.0 > -0.0`).
#[inline]
fn det_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64_from_bits(CANON_NAN_BITS);
    }
    if a > b {
        a
    } else if b > a {
        b
    } else if a.is_sign_positive() {
        a
    } else {
        b
    }
}

/// Deterministic IEEE-754 clamp `min(hi, max(lo, x))`.
#[inline]
fn det_clamp(x: f64, lo: f64, hi: f64) -> f64 {
    det_min(hi, det_max(lo, x))
}

/// Deterministic, zero-`libm`, zero-FMA Hermite `smoothstep(edge0, edge1, x)`.
///
/// Matches Ruchy's `smoothstep_f64` formula `t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
/// t * t * (3.0 - 2.0 * t)` with NaN normalized to [`CANON_NAN_BITS`].
/// Note: when `edge0 == edge1` with signed zeros (`+0.0` vs `-0.0`) or when
/// `edge1 - edge0` overflows to `+-Inf`, IEEE-754 division semantics apply
/// verbatim.
#[inline]
pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = det_clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    canon_nan(t * t * (3.0 - 2.0 * t))
}

/// Deterministic, zero-`libm`, zero-FMA `tanh(x)`.
///
/// Matches Ruchy's `tanh_f64` formula bit-for-bit (saturated at `|x| >= 20.0`,
/// cubic Taylor polynomial for `|x| < 1e-4`, `(exp(2x) - 1) / (exp(2x) + 1)`
/// otherwise), with NaN normalized to [`CANON_NAN_BITS`].
pub fn tanh(x: f64) -> f64 {
    if x.is_nan() {
        f64_from_bits(CANON_NAN_BITS)
    } else if x >= 20.0 {
        1.0
    } else if x <= -20.0 {
        -1.0
    } else {
        let ax = if x < 0.0 { 0.0 - x } else { x };
        if ax < 0.0001 {
            x * (1.0 - x * x * (1.0 / 3.0))
        } else {
            let e = exp(2.0 * x);
            canon_nan((e - 1.0) / (e + 1.0))
        }
    }
}

/// FNV-1a 64-bit digests for all six frozen math functions and their combined hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigestReport {
    /// FNV-1a 64-bit digest over `exp` golden vectors.
    pub exp: u64,
    /// FNV-1a 64-bit digest over `ln` golden vectors.
    pub ln: u64,
    /// FNV-1a 64-bit digest over `sigmoid` golden vectors.
    pub sigmoid: u64,
    /// FNV-1a 64-bit digest over `lerp` golden vectors.
    pub lerp: u64,
    /// FNV-1a 64-bit digest over `smoothstep` golden vectors.
    pub smoothstep: u64,
    /// FNV-1a 64-bit digest over `tanh` golden vectors.
    pub tanh: u64,
    /// FNV-1a 64-bit combined digest over the six per-function digests.
    pub combined: u64,
}

/// Summary returned by [`verify_all`] when all checks pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificationSummary {
    /// Total number of verification assertions executed.
    pub checks_passed: usize,
    /// Maximum ULP distance observed for `exp` against `f64::exp` on the test grid.
    pub max_exp_ulp: u64,
    /// Maximum ULP distance observed for `ln` against `f64::ln` on the test grid.
    pub max_ln_ulp: u64,
    /// Computed golden vector digests.
    pub digests: DigestReport,
}

#[inline]
fn fnv1a_update_u64(mut hash: u64, word: u64) -> u64 {
    for byte in word.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Returns the deterministic unary golden vector grid covering normal values,
/// subnormals, signed zeros, infinities, overflow/underflow boundaries, and NaN.
pub fn golden_unary_inputs() -> Vec<f64> {
    let base = [
        0.0,
        f64_from_bits(1),                     // smallest positive subnormal
        f64_from_bits(0x000f_ffff_ffff_ffff), // largest subnormal
        f64::MIN_POSITIVE,
        1.0e-300,
        1.0e-8,
        5.0e-5,
        1.0e-4,
        0.25,
        0.5,
        1.0,
        std::f64::consts::SQRT_2,
        1.5,
        2.0,
        10.0,
        19.999_999,
        20.0,
        100.0,
        709.0,
        709.782_712_893_384,
        709.782_712_893_385,
        745.133_219_101_941_2,
        745.2,
        1.0e300,
        f64::MAX,
        f64::INFINITY,
        f64::NAN,
    ];
    let mut out = Vec::with_capacity(base.len() * 2);
    for &x in &base {
        out.push(x);
        out.push(-x);
    }
    out
}

/// Computes the deterministic FNV-1a 64-bit golden vector digests for all six functions.
///
/// All six functions canonicalize NaN outputs to [`CANON_NAN_BITS`], so raw
/// [`f64_to_bits`] values are hashed directly without masking NaN divergence.
pub fn compute_digests() -> DigestReport {
    let inputs = golden_unary_inputs();

    let mut h_exp = FNV_OFFSET_BASIS;
    let mut h_ln = FNV_OFFSET_BASIS;
    let mut h_sigmoid = FNV_OFFSET_BASIS;
    let mut h_tanh = FNV_OFFSET_BASIS;

    for &x in &inputs {
        h_exp = fnv1a_update_u64(h_exp, f64_to_bits(exp(x)));
        h_ln = fnv1a_update_u64(h_ln, f64_to_bits(ln(x)));
        h_sigmoid = fnv1a_update_u64(h_sigmoid, f64_to_bits(sigmoid(x)));
        h_tanh = fnv1a_update_u64(h_tanh, f64_to_bits(tanh(x)));
    }

    let pairs = [
        (0.0, 1.0),
        (-1.0, 1.0),
        (0.25, 3.0),
        (-10.0, 10.0),
        (1.0, 1.0),
        (2.0, -2.0),
    ];
    let mut h_lerp = FNV_OFFSET_BASIS;
    let mut h_smoothstep = FNV_OFFSET_BASIS;
    for &(a, b) in &pairs {
        for &x in &inputs {
            h_lerp = fnv1a_update_u64(h_lerp, f64_to_bits(lerp(a, b, x)));
            h_smoothstep = fnv1a_update_u64(h_smoothstep, f64_to_bits(smoothstep(a, b, x)));
        }
    }

    let mut combined = FNV_OFFSET_BASIS;
    for h in [h_exp, h_ln, h_sigmoid, h_lerp, h_smoothstep, h_tanh] {
        combined = fnv1a_update_u64(combined, h);
    }

    DigestReport {
        exp: h_exp,
        ln: h_ln,
        sigmoid: h_sigmoid,
        lerp: h_lerp,
        smoothstep: h_smoothstep,
        tanh: h_tanh,
        combined,
    }
}

/// Computes the ULP distance between two finite IEEE-754 `f64` values.
fn ulp_distance(a: f64, b: f64) -> Option<u64> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let to_ordered = |x: f64| -> u64 {
        let bits = f64_to_bits(x);
        if (bits >> 63) != 0 {
            !bits
        } else {
            bits ^ (1_u64 << 63)
        }
    };
    let oa = to_ordered(a);
    let ob = to_ordered(b);
    Some(oa.abs_diff(ob))
}

fn check(cond: bool, msg: &str, count: &mut usize) -> Result<(), String> {
    if cond {
        *count += 1;
        Ok(())
    } else {
        Err(msg.to_string())
    }
}

fn verify_ieee_primitives(count: &mut usize) -> Result<(), String> {
    let samples = [
        0.0_f64,
        -0.0_f64,
        1.0,
        -1.0,
        f64::MIN_POSITIVE,
        f64_from_bits(1),
        f64_from_bits(0x000f_ffff_ffff_ffff),
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64_from_bits(CANON_NAN_BITS),
    ];
    for &x in &samples {
        let bits = f64_to_bits(x);
        let rt = f64_from_bits(bits);
        check(
            f64_to_bits(rt) == bits,
            "f64_to_bits/f64_from_bits round-trip mismatch",
            count,
        )?;
        let reconstructed =
            shl_u64(ieee_sign_bit(x), 63) | shl_u64(ieee_biased_exponent(x), 52) | ieee_mantissa(x);
        check(
            reconstructed == bits,
            "IEEE-754 field decomposition mismatch",
            count,
        )?;
    }

    check(ieee_sign_bit(0.0) == 0, "+0.0 sign bit must be 0", count)?;
    check(ieee_sign_bit(-0.0) == 1, "-0.0 sign bit must be 1", count)?;
    check(
        ieee_biased_exponent(1.0) == 1023,
        "1.0 biased exponent must be 1023",
        count,
    )?;
    check(ieee_mantissa(1.0) == 0, "1.0 mantissa must be 0", count)?;
    check(
        ieee_biased_exponent(f64_from_bits(1)) == 0,
        "subnormal exponent must be 0",
        count,
    )?;
    check(
        ieee_mantissa(f64_from_bits(1)) == 1,
        "smallest subnormal mantissa must be 1",
        count,
    )?;
    check(
        ieee_biased_exponent(f64::INFINITY) == 0x7ff,
        "+Inf exponent must be 0x7ff",
        count,
    )?;
    check(
        ieee_mantissa(f64::INFINITY) == 0,
        "+Inf mantissa must be 0",
        count,
    )?;

    check(shl_u64(1, 0) == 1, "shl_u64(1, 0) == 1", count)?;
    check(
        shl_u64(1, 63) == 0x8000_0000_0000_0000,
        "shl_u64(1, 63)",
        count,
    )?;
    check(
        shl_u64(u64::MAX, 64) == 0,
        "shl_u64 shift >= 64 == 0",
        count,
    )?;
    check(shl_u64(u64::MAX, 100) == 0, "shl_u64 shift 100 == 0", count)?;
    check(shr_u64(u64::MAX, 0) == u64::MAX, "shr_u64(MAX, 0)", count)?;
    check(
        shr_u64(0x8000_0000_0000_0000, 63) == 1,
        "shr_u64(MSB, 63) == 1",
        count,
    )?;
    check(
        shr_u64(u64::MAX, 64) == 0,
        "shr_u64 shift >= 64 == 0",
        count,
    )?;
    check(shr_u64(u64::MAX, 100) == 0, "shr_u64 shift 100 == 0", count)?;
    check(
        mask_u64(0xdead_beef_cafe_babe, 0x00ff_00ff) == 0x00fe_00be,
        "mask_u64 exact",
        count,
    )?;
    Ok(())
}

fn verify_nan_canonicalization(count: &mut usize) -> Result<(), String> {
    let nans = [
        f64::NAN,
        f64_from_bits(0xfff8_0000_0000_0000), // negative qNaN
        f64_from_bits(0x7ff0_0000_0000_0001), // signaling NaN
        f64_from_bits(0x7ff8_0000_0000_0042), // payloaded qNaN
    ];
    for &nan in &nans {
        check(
            f64_to_bits(exp(nan)) == CANON_NAN_BITS,
            "exp(NaN) must return CANON_NAN_BITS",
            count,
        )?;
        check(
            f64_to_bits(ln(nan)) == CANON_NAN_BITS,
            "ln(NaN) must return CANON_NAN_BITS",
            count,
        )?;
        check(
            f64_to_bits(sigmoid(nan)) == CANON_NAN_BITS,
            "sigmoid(NaN) must return CANON_NAN_BITS",
            count,
        )?;
        check(
            f64_to_bits(tanh(nan)) == CANON_NAN_BITS,
            "tanh(NaN) must return CANON_NAN_BITS",
            count,
        )?;
        check(
            f64_to_bits(lerp(nan, 1.0, 0.5)) == CANON_NAN_BITS,
            "lerp(NaN, ..) must return CANON_NAN_BITS",
            count,
        )?;
        check(
            f64_to_bits(smoothstep(0.0, 1.0, nan)) == CANON_NAN_BITS,
            "smoothstep(.., NaN) must return CANON_NAN_BITS",
            count,
        )?;
    }
    // 0.0 * Inf yields negative qNaN on x86-64 vs positive qNaN on ARM64;
    // lerp must canonicalize it to CANON_NAN_BITS everywhere.
    check(
        f64_to_bits(lerp(0.0, f64::INFINITY, 0.0)) == CANON_NAN_BITS,
        "lerp(0.0, +Inf, 0.0) must return CANON_NAN_BITS",
        count,
    )?;
    check(
        f64_to_bits(smoothstep(1.0, 1.0, 1.0)) == CANON_NAN_BITS,
        "smoothstep degenerate 0/0 must return CANON_NAN_BITS",
        count,
    )?;
    Ok(())
}

fn verify_edge_cases(count: &mut usize) -> Result<(), String> {
    verify_nan_canonicalization(count)?;

    // exp edge cases
    check(
        exp(f64::INFINITY) == f64::INFINITY,
        "exp(+Inf) == +Inf",
        count,
    )?;
    check(
        f64_to_bits(exp(f64::NEG_INFINITY)) == 0,
        "exp(-Inf) == +0.0",
        count,
    )?;
    check(
        exp(0.0) == 1.0 && exp(-0.0) == 1.0,
        "exp(+-0.0) == 1.0",
        count,
    )?;
    // Matches det_exp_f64 saturation for k = 1024 (x >= ~709.436)
    check(
        exp(709.5) == f64::INFINITY,
        "exp(709.5) matches det_exp_f64 k=1024 saturation",
        count,
    )?;
    check(
        exp(710.0) == f64::INFINITY,
        "exp(710.0) overflows to +Inf",
        count,
    )?;
    check(
        f64_to_bits(exp(-746.0)) == 0,
        "exp(-746.0) underflows to +0.0",
        count,
    )?;
    let exp_sub = exp(-720.0);
    check(
        exp_sub > 0.0 && exp_sub < f64::MIN_POSITIVE,
        "exp(-720.0) produces positive subnormal",
        count,
    )?;

    // ln edge cases
    check(
        f64_to_bits(ln(-1.0)) == CANON_NAN_BITS,
        "ln(-1.0) must be canonical NaN",
        count,
    )?;
    check(
        ln(0.0) == f64::NEG_INFINITY && ln(-0.0) == f64::NEG_INFINITY,
        "ln(+-0.0) == -Inf",
        count,
    )?;
    check(
        ln(f64::INFINITY) == f64::INFINITY,
        "ln(+Inf) == +Inf",
        count,
    )?;
    check(ln(1.0) == 0.0, "ln(1.0) == 0.0", count)?;
    let ln_sub = ln(f64_from_bits(1));
    check(
        ln_sub.is_finite() && (ln_sub - f64_from_bits(1).ln()).abs() < 1.0e-12,
        "ln(smallest subnormal) accurate",
        count,
    )?;

    // sigmoid edge cases
    check(
        sigmoid(0.0) == 0.5 && sigmoid(-0.0) == 0.5,
        "sigmoid(+-0.0) == 0.5",
        count,
    )?;
    check(sigmoid(f64::INFINITY) == 1.0, "sigmoid(+Inf) == 1.0", count)?;
    check(
        sigmoid(f64::NEG_INFINITY) == 0.0,
        "sigmoid(-Inf) == 0.0",
        count,
    )?;
    check(sigmoid(800.0) == 1.0, "sigmoid(800.0) == 1.0", count)?;
    check(sigmoid(-800.0) == 0.0, "sigmoid(-800.0) == 0.0", count)?;

    // tanh edge cases
    check(tanh(f64::INFINITY) == 1.0, "tanh(+Inf) == 1.0", count)?;
    check(tanh(f64::NEG_INFINITY) == -1.0, "tanh(-Inf) == -1.0", count)?;
    check(
        f64_to_bits(tanh(0.0)) == f64_to_bits(0.0),
        "tanh(+0.0) == +0.0",
        count,
    )?;
    check(
        f64_to_bits(tanh(-0.0)) == f64_to_bits(-0.0),
        "tanh(-0.0) == -0.0",
        count,
    )?;
    check(
        tanh(20.0) == 1.0 && tanh(-20.0) == -1.0,
        "tanh(+-20.0) == +-1.0",
        count,
    )?;
    // Branch boundary continuity at |x| = 1e-4 matches det_tanh_f64
    check(
        (tanh(-1.0e-4) - tanh(-1.0e-4_f64.next_down())).abs() < 1.0e-16,
        "tanh branch boundary continuity at -1e-4",
        count,
    )?;

    // lerp edge cases
    check(lerp(2.0, 8.0, 0.0) == 2.0, "lerp(2, 8, 0) == 2", count)?;
    check(lerp(2.0, 8.0, 1.0) == 8.0, "lerp(2, 8, 1) == 8", count)?;
    check(lerp(2.0, 8.0, 0.5) == 5.0, "lerp(2, 8, 0.5) == 5", count)?;

    // smoothstep edge cases
    check(
        smoothstep(0.0, 1.0, -5.0) == 0.0,
        "smoothstep below edge0 == 0",
        count,
    )?;
    check(
        smoothstep(0.0, 1.0, 0.0) == 0.0,
        "smoothstep at edge0 == 0",
        count,
    )?;
    check(
        smoothstep(0.0, 1.0, 0.5) == 0.5,
        "smoothstep midpoint == 0.5",
        count,
    )?;
    check(
        smoothstep(0.0, 1.0, 1.0) == 1.0,
        "smoothstep at edge1 == 1",
        count,
    )?;
    check(
        smoothstep(0.0, 1.0, 5.0) == 1.0,
        "smoothstep above edge1 == 1",
        count,
    )?;
    check(
        smoothstep(0.0, -0.0, 2.0) == 0.0 && smoothstep(-0.0, 0.0, 2.0) == 1.0,
        "smoothstep signed-zero edge semantics match det_smoothstep_f64",
        count,
    )?;
    Ok(())
}

fn verify_monotonicity_and_symmetry(count: &mut usize) -> Result<(), String> {
    let mono_grid = [
        -100.0, -25.0, -20.0, -10.0, -2.0, -1.0, -0.5, -1.0e-4, -1.0e-5, 0.0, 1.0e-5, 1.0e-4, 0.5,
        1.0, 2.0, 10.0, 20.0, 25.0, 100.0,
    ];
    for w in mono_grid.windows(2) {
        let (a, b) = (w[0], w[1]);
        check(exp(a) <= exp(b), "exp monotonicity violated", count)?;
        check(
            sigmoid(a) <= sigmoid(b),
            "sigmoid monotonicity violated",
            count,
        )?;
        check(tanh(a) <= tanh(b), "tanh monotonicity violated", count)?;
        check(
            lerp(-10.0, 10.0, a) <= lerp(-10.0, 10.0, b),
            "lerp monotonicity violated",
            count,
        )?;
        check(
            smoothstep(-10.0, 10.0, a) <= smoothstep(-10.0, 10.0, b),
            "smoothstep monotonicity violated",
            count,
        )?;
    }

    let pos_grid = [
        f64_from_bits(1),
        f64_from_bits(0x000f_ffff_ffff_ffff),
        f64::MIN_POSITIVE,
        1.0e-100,
        1.0e-5,
        0.5,
        1.0,
        2.0,
        10.0,
        1.0e100,
        f64::MAX,
    ];
    for w in pos_grid.windows(2) {
        check(ln(w[0]) <= ln(w[1]), "ln monotonicity violated", count)?;
    }

    let sym_grid = [1.0e-6, 5.0e-5, 1.0e-4, 0.1, 0.5, 1.0, 3.0, 10.0, 20.0, 50.0];
    for &x in &sym_grid {
        let tanh_err = (tanh(x) + tanh(-x)).abs();
        check(tanh_err < 1.0e-14, "tanh odd symmetry violated", count)?;
        let sig_err = ((sigmoid(x) + sigmoid(-x)) - 1.0).abs();
        check(
            sig_err < 1.0e-14,
            "sigmoid complement symmetry violated",
            count,
        )?;
    }
    Ok(())
}

fn verify_exp_ln_ulp_accuracy(count: &mut usize) -> Result<(u64, u64), String> {
    let mut max_exp_ulp = 0_u64;
    for i in -700..=709 {
        let x = f64::from(i) * 0.997;
        let got = exp(x);
        let expected = x.exp();
        let dist = ulp_distance(got, expected).ok_or_else(|| {
            format!("exp({x}) non-finite mismatch: got={got} expected={expected}")
        })?;
        if dist > max_exp_ulp {
            max_exp_ulp = dist;
        }
        check(
            dist <= 64,
            "exp ULP accuracy bound exceeded (> 64 ULP)",
            count,
        )?;
    }

    // Full positive normal sweep from MIN_POSITIVE up to f64::MAX (~1232 half-decades)
    let mut max_ln_ulp = 0_u64;
    let mut x = f64::MIN_POSITIVE;
    let mut steps = 0_usize;
    while x.is_finite() && steps < 1300 {
        let got = ln(x);
        let expected = x.ln();
        let dist = ulp_distance(got, expected)
            .ok_or_else(|| format!("ln({x}) non-finite mismatch: got={got} expected={expected}"))?;
        if dist > max_ln_ulp {
            max_ln_ulp = dist;
        }
        check(
            dist <= 256,
            "ln ULP accuracy bound exceeded (> 256 ULP)",
            count,
        )?;
        x *= 10.0_f64.sqrt();
        steps += 1;
    }

    // Dense sweep around (0.5, 2.0) including near sqrt(2) where e == 0
    for i in 0..=150 {
        let v = 0.5 + f64::from(i) * 0.01;
        let got = ln(v);
        let expected = v.ln();
        let dist = ulp_distance(got, expected)
            .ok_or_else(|| format!("ln({v}) non-finite mismatch: got={got} expected={expected}"))?;
        if dist > max_ln_ulp {
            max_ln_ulp = dist;
        }
        check(
            dist <= 256,
            "ln dense (0.5..=2.0) ULP bound exceeded (> 256 ULP)",
            count,
        )?;
    }
    for &v in &[
        std::f64::consts::SQRT_2.next_down(),
        std::f64::consts::SQRT_2,
    ] {
        let got = ln(v);
        let expected = v.ln();
        let dist = ulp_distance(got, expected)
            .ok_or_else(|| format!("ln({v}) non-finite mismatch: got={got} expected={expected}"))?;
        if dist > max_ln_ulp {
            max_ln_ulp = dist;
        }
        check(
            dist <= 256,
            "ln near-sqrt(2) ULP bound exceeded (> 256 ULP)",
            count,
        )?;
    }

    // Subnormal ln accuracy check
    for shift in [0_u32, 10, 25, 40, 51] {
        let sub = f64_from_bits(shl_u64(1, shift));
        let got = ln(sub);
        let expected = sub.ln();
        let dist = ulp_distance(got, expected)
            .ok_or_else(|| format!("ln(subnormal {sub:e}) non-finite mismatch"))?;
        if dist > max_ln_ulp {
            max_ln_ulp = dist;
        }
        check(
            dist <= 256,
            "ln subnormal ULP accuracy bound exceeded (> 256 ULP)",
            count,
        )?;
    }

    Ok((max_exp_ulp, max_ln_ulp))
}

/// Runs the complete frozen reference verification suite:
/// - IEEE-754 bit-level primitive round-trips and field extraction
/// - Edge cases (canonical NaN, `+-Inf`, `+-0.0`, subnormals, overflow/underflow)
/// - Monotonicity and symmetry properties
/// - ULP accuracy of `exp` and `ln` against `f64::exp` and `f64::ln`
/// - Deterministic FNV-1a 64-bit golden vector digest comparison
pub fn verify_all() -> Result<VerificationSummary, String> {
    let mut checks_passed = 0_usize;
    verify_ieee_primitives(&mut checks_passed)?;
    verify_edge_cases(&mut checks_passed)?;
    verify_monotonicity_and_symmetry(&mut checks_passed)?;
    let (max_exp_ulp, max_ln_ulp) = verify_exp_ln_ulp_accuracy(&mut checks_passed)?;

    let digests = compute_digests();
    check(
        digests.exp == EXPECTED_EXP_DIGEST,
        "exp golden digest mismatch",
        &mut checks_passed,
    )?;
    check(
        digests.ln == EXPECTED_LN_DIGEST,
        "ln golden digest mismatch",
        &mut checks_passed,
    )?;
    check(
        digests.sigmoid == EXPECTED_SIGMOID_DIGEST,
        "sigmoid golden digest mismatch",
        &mut checks_passed,
    )?;
    check(
        digests.lerp == EXPECTED_LERP_DIGEST,
        "lerp golden digest mismatch",
        &mut checks_passed,
    )?;
    check(
        digests.smoothstep == EXPECTED_SMOOTHSTEP_DIGEST,
        "smoothstep golden digest mismatch",
        &mut checks_passed,
    )?;
    check(
        digests.tanh == EXPECTED_TANH_DIGEST,
        "tanh golden digest mismatch",
        &mut checks_passed,
    )?;
    check(
        digests.combined == EXPECTED_COMBINED_DIGEST,
        "combined golden digest mismatch",
        &mut checks_passed,
    )?;

    Ok(VerificationSummary {
        checks_passed,
        max_exp_ulp,
        max_ln_ulp,
        digests,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_all_passes() {
        let summary = verify_all().expect("verify_all must pass");
        assert!(summary.checks_passed > 2500);
        assert!(summary.max_exp_ulp <= 64);
        assert!(summary.max_ln_ulp <= 256);
    }

    #[test]
    fn ieee_bit_primitives_handle_special_values() {
        assert_eq!(ieee_sign_bit(-0.0), 1);
        assert_eq!(ieee_biased_exponent(-0.0), 0);
        assert_eq!(ieee_mantissa(-0.0), 0);

        assert_eq!(ieee_sign_bit(f64::NEG_INFINITY), 1);
        assert_eq!(ieee_biased_exponent(f64::NEG_INFINITY), 0x7ff);
        assert_eq!(ieee_mantissa(f64::NEG_INFINITY), 0);

        assert_eq!(shl_u64(0x1234, 64), 0);
        assert_eq!(shr_u64(0x1234, 64), 0);
        assert_eq!(mask_u64(0xffff, 0x0f0f), 0x0f0f);
    }

    #[test]
    fn exp_and_ln_round_trip() {
        for &x in &[-50.0, -5.0, -0.25, 0.0, 0.25, 5.0, 50.0] {
            let rt = ln(exp(x));
            assert!((rt - x).abs() < 1.0e-12, "ln(exp({x})) = {rt}");
        }
    }

    #[test]
    fn sigmoid_bounds_and_midpoint() {
        assert_eq!(sigmoid(0.0), 0.5);
        assert_eq!(sigmoid(f64::INFINITY), 1.0);
        assert_eq!(sigmoid(f64::NEG_INFINITY), 0.0);
        for &x in &[-10.0, -1.0, 0.0, 1.0, 10.0] {
            let y = sigmoid(x);
            assert!((0.0..=1.0).contains(&y));
        }
    }

    #[test]
    fn lerp_endpoints_and_extrapolation() {
        assert_eq!(lerp(10.0, 20.0, 0.0), 10.0);
        assert_eq!(lerp(10.0, 20.0, 1.0), 20.0);
        assert_eq!(lerp(10.0, 20.0, 0.25), 12.5);
        assert_eq!(lerp(10.0, 20.0, 2.0), 30.0);
        assert_eq!(lerp(10.0, 20.0, -1.0), 0.0);
    }

    #[test]
    fn smoothstep_clamping_and_hermite_values() {
        assert_eq!(smoothstep(2.0, 4.0, 1.0), 0.0);
        assert_eq!(smoothstep(2.0, 4.0, 2.0), 0.0);
        assert_eq!(smoothstep(2.0, 4.0, 2.5), 0.15625);
        assert_eq!(smoothstep(2.0, 4.0, 3.0), 0.5);
        assert_eq!(smoothstep(2.0, 4.0, 3.5), 0.84375);
        assert_eq!(smoothstep(2.0, 4.0, 4.0), 1.0);
        assert_eq!(smoothstep(2.0, 4.0, 5.0), 1.0);
    }

    #[test]
    fn tanh_small_angle_and_saturation() {
        let small = 5.0e-5;
        let expected_small = small * (1.0 - small * small * (1.0 / 3.0));
        assert_eq!(f64_to_bits(tanh(small)), f64_to_bits(expected_small));
        assert_eq!(tanh(20.0), 1.0);
        assert_eq!(tanh(-20.0), -1.0);
        assert_eq!(tanh(1000.0), 1.0);
        assert_eq!(tanh(-1000.0), -1.0);
    }

    #[test]
    fn digests_are_deterministic() {
        let d1 = compute_digests();
        let d2 = compute_digests();
        assert_eq!(d1, d2);
        assert_ne!(d1.combined, 0);
    }
}
