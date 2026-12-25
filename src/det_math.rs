//! Deterministic, zero-`libm`, zero-FMA IEEE-754 math (`exp_f64`, `ln_f64`,
//! `sqrt_f64`, `sqrt_f32`, `is_finite_f64`, `is_finite_f32`).
//!
//! Every operation uses only IEEE-754 `+`, `-`, `*`, `/`, `sqrt`, and bit-casts
//! so VM, x86-64 JIT, ARM64 JIT, Direct WASM, and transpiled Rust produce
//! bit-identical results across architectures.

// The emitted text has its constants as numbers, and four of its functions
// are used here by a test only.
#![allow(clippy::approx_constant, clippy::excessive_precision)]
#![cfg_attr(not(test), allow(dead_code))]

const CANON_NAN_F64: f64 = f64::from_bits(0x7ff8_0000_0000_0000);
const CANON_NAN_F32: f32 = f32::from_bits(0x7fc0_0000);

#[inline]
pub fn canon_f64(x: f64) -> f64 {
    if x.is_nan() {
        CANON_NAN_F64
    } else {
        x
    }
}

#[inline]
pub fn canon_f32(x: f32) -> f32 {
    if x.is_nan() {
        CANON_NAN_F32
    } else {
        x
    }
}

#[inline]
pub fn sqrt_f64(x: f64) -> f64 {
    // Not `canon_f64`: rustc knows that a root is a NaN below zero, and leaves
    // out a test of the root for one, with the sign that the machine gives it.
    let bits = x.sqrt().to_bits();
    let nan = bits << 1 > f64::INFINITY.to_bits() << 1;
    f64::from_bits(if nan { CANON_NAN_F64.to_bits() } else { bits })
}

#[inline]
pub fn sqrt_f32(x: f32) -> f32 {
    let bits = x.sqrt().to_bits();
    let nan = bits << 1 > f32::INFINITY.to_bits() << 1;
    f32::from_bits(if nan { CANON_NAN_F32.to_bits() } else { bits })
}

#[inline]
pub fn is_finite_f64(x: f64) -> bool {
    (x.to_bits() & 0x7ff0_0000_0000_0000) != 0x7ff0_0000_0000_0000
}

#[inline]
pub fn is_finite_f32(x: f32) -> bool {
    (x.to_bits() & 0x7f80_0000) != 0x7f80_0000
}

/// Pure IEEE-754 no-FMA `exp(x)` via Cody-Waite range reduction + degree-11 Horner polynomial
/// for `exp(r)` on `|r| <= ln(2)/2`.
/// Relative error < 2e-15 over the full normal range; exact on NaN / +/-Inf / overflow / underflow.
pub fn exp_f64(x: f64) -> f64 {
    det_exp_f64(x)
}

/// Pure IEEE-754 no-FMA `ln(x)` via exponent extraction (a subnormal is normalized
/// first) + odd-series Horner polynomial.
/// Relative error < 1e-14 over all positive finite `f64`.
pub fn ln_f64(x: f64) -> f64 {
    det_ln_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `sin_f64(x)`. It shares a core with
/// `cos_f64`, where `q_off = 0` computes `sin(x)` and `q_off = 1` `cos(x)`:
/// Cody-Waite range reduction mod `pi/2` and degree-15/14 Horner polynomials.
pub fn sin_f64(x: f64) -> f64 {
    det_sin_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `cos_f64(x)`.
pub fn cos_f64(x: f64) -> f64 {
    det_cos_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `tanh_f64(x)`.
/// Exact to `< 2 ULP` everywhere and 0-ULP bit-identical across VM, JIT, Direct WASM, and Rust.
pub fn tanh_f64(x: f64) -> f64 {
    // ruchy replace det_math.ruchy:tanh as-written use=exp_f64
    if x.is_nan() {
        f64::NAN
    } else if x >= 20.0 {
        1.0
    } else if x <= -20.0 {
        -1.0
    } else {
        let v1: f64 = if x < 0.0 { 0.0 - x } else { x };
        if v1 < 0.0001 {
            x * (1.0 - x * x * (1.0 / 3.0))
        } else {
            let v2 = exp_f64(2.0 * x);
            (v2 - 1.0) / (v2 + 1.0)
        }
    }
}

/// Deterministic, zero-`libm`, zero-FMA `atan2_f64(y, x)`.
/// Uses `tan(pi/12)` reduction + degree-21 Horner polynomial; `< 1e-14` accuracy and
/// 0-ULP bit-identical across VM, JIT, Direct WASM, and Rust.
pub fn atan2_f64(y: f64, x: f64) -> f64 {
    det_atan2_f64(y, x)
}

/// Deterministic, zero-`libm`, zero-FMA `pow_f64(base, exp)`.
/// Exact 0-ULP bit-identical across VM, JIT, Direct WASM, and Rust.
pub fn pow_f64(base: f64, exp: f64) -> f64 {
    det_pow_f64(base, exp)
}

/// Deterministic IEEE-754-2019 `min_f64(a, b)` bit-identical to WASM 1.0 `f64.min` (`0xa4`).
pub fn min_f64(a: f64, b: f64) -> f64 {
    det_min_f64(a, b)
}

/// Deterministic IEEE-754-2019 `max_f64(a, b)` bit-identical to WASM 1.0 `f64.max` (`0xa5`).
pub fn max_f64(a: f64, b: f64) -> f64 {
    det_max_f64(a, b)
}

/// Deterministic, zero-`libm`, zero-FMA `atan_f64(x)` via `atan2_f64(x, 1.0)`.
#[inline]
pub fn atan_f64(x: f64) -> f64 {
    det_atan_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `asin_f64(x)` via `atan2_f64(x, sqrt(1 - x^2))`.
#[inline]
pub fn asin_f64(x: f64) -> f64 {
    det_asin_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `acos_f64(x)` via `atan2_f64(sqrt(1 - x^2), x)`.
#[inline]
pub fn acos_f64(x: f64) -> f64 {
    det_acos_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `sinh_f64(x)` via `0.5 * (exp(x) - exp(-x))`.
#[inline]
pub fn sinh_f64(x: f64) -> f64 {
    det_sinh_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `cosh_f64(x)` via `0.5 * (exp(x) + exp(-x))`.
#[inline]
pub fn cosh_f64(x: f64) -> f64 {
    det_cosh_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `log2_f64(x)` via `ln_f64(x) * LOG2_E`.
#[inline]
pub fn log2_f64(x: f64) -> f64 {
    det_log2_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `log10_f64(x)` via `ln_f64(x) * LOG10_E`.
#[inline]
pub fn log10_f64(x: f64) -> f64 {
    det_log10_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `tan_f64(x)` via `sin_f64(x) / cos_f64(x)`.
#[inline]
pub fn tan_f64(x: f64) -> f64 {
    det_tan_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `hypot_f64(x, y)` via `sqrt(x*x + y*y)`.
#[inline]
pub fn hypot_f64(x: f64, y: f64) -> f64 {
    det_hypot_f64(x, y)
}

/// Deterministic, zero-`libm`, zero-FMA `expm1_f64(x)` with small-x Taylor branch.
#[inline]
pub fn expm1_f64(x: f64) -> f64 {
    det_expm1_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `ln1p_f64(x)` with small-x Taylor branch.
#[inline]
pub fn ln1p_f64(x: f64) -> f64 {
    det_ln1p_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `sigmoid_f64(x) = 1 / (1 + exp(-x))`.
#[inline]
pub fn sigmoid_f64(x: f64) -> f64 {
    // ruchy replace det_math.ruchy:sigmoid as-written use=exp_f64
    1.0 / (1.0 + exp_f64(0.0 - x))
}

/// Deterministic, zero-`libm`, zero-FMA overflow-safe `softplus_f64(x)`.
#[inline]
pub fn softplus_f64(x: f64) -> f64 {
    det_softplus_f64(x)
}

/// Deterministic IEEE-754 `clamp_f64(x, lo, hi) = min(hi, max(lo, x))`.
#[inline]
pub fn clamp_f64(x: f64, lo: f64, hi: f64) -> f64 {
    det_clamp_f64(x, lo, hi)
}

/// Deterministic, zero-`libm`, zero-FMA `lerp_f64(a, b, t) = a + (b - a) * t`.
#[inline]
pub fn lerp_f64(a: f64, b: f64, t: f64) -> f64 {
    // ruchy replace det_math.ruchy:lerp as-written
    a + (b - a) * t
}

/// Deterministic, zero-`libm`, zero-FMA Hermite `smoothstep_f64(e0, e1, x)`.
#[inline]
pub fn smoothstep_f64(e0: f64, e1: f64, x: f64) -> f64 {
    // ruchy replace det_math.ruchy:smoothstep as-written use=clamp_f64
    let v1 = clamp_f64((x - e0) / (e1 - e0), 0.0, 1.0);
    v1 * v1 * (3.0 - 2.0 * v1)
}

/// Deterministic IEEE-754-2019 / WASM `f32.abs`.
#[inline]
pub fn abs_f32(x: f32) -> f32 {
    x.abs()
}
/// Deterministic IEEE-754-2019 / WASM `f32.ceil`.
#[inline]
pub fn ceil_f32(x: f32) -> f32 {
    x.ceil()
}
/// Deterministic IEEE-754-2019 / WASM `f32.floor`.
#[inline]
pub fn floor_f32(x: f32) -> f32 {
    x.floor()
}
/// Deterministic IEEE-754-2019 / WASM `f32.trunc`.
#[inline]
pub fn trunc_f32(x: f32) -> f32 {
    x.trunc()
}
/// Deterministic IEEE-754-2019 / WASM `f32.nearest` (round ties to even).
#[inline]
pub fn nearest_f32(x: f32) -> f32 {
    x.round_ties_even()
}
/// Deterministic IEEE-754-2019 / WASM `f32.min` (NaN-propagating, -0.0 < +0.0).
#[inline]
pub fn min_f32(a: f32, b: f32) -> f32 {
    det_min_f32(a, b)
}
/// Deterministic IEEE-754-2019 / WASM `f32.max` (NaN-propagating, +0.0 > -0.0).
#[inline]
pub fn max_f32(a: f32, b: f32) -> f32 {
    det_max_f32(a, b)
}
/// `a` with the sign of `b`. A NaN has no sign a program can count on: the
/// one a machine makes is negative on x86-64 and positive on arm64. So a
/// NaN `b` counts as positive, here and in every engine.
#[inline]
pub fn copysign_f64(a: f64, b: f64) -> f64 {
    a.copysign(canon_f64(b))
}

/// `copysign_f64` for `f32`.
#[inline]
pub fn copysign_f32(a: f32, b: f32) -> f32 {
    a.copysign(canon_f32(b))
}

/// Deterministic IEEE-754 `clamp_f32(x, lo, hi) = min(hi, max(lo, x))`.
#[inline]
pub fn clamp_f32(x: f32, lo: f32, hi: f32) -> f32 {
    det_clamp_f32(x, lo, hi)
}
/// Deterministic zero-FMA `lerp_f32(a, b, t) = a + (b - a) * t`.
#[inline]
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    det_lerp_f32(a, b, t)
}
/// `a * b + c`, rounded once.
#[inline]
pub fn fma_f32(a: f32, b: f32, c: f32) -> f32 {
    det_fma_f32(a, b, c)
}
/// Deterministic zero-FMA Hermite `smoothstep_f32(e0, e1, x)`.
#[inline]
pub fn smoothstep_f32(e0: f32, e1: f32, x: f32) -> f32 {
    det_smoothstep_f32(e0, e1, x)
}
/// Deterministic zero-FMA `hypot_f32(x, y) = sqrt(x*x + y*y)`.
#[inline]
pub fn hypot_f32(x: f32, y: f32) -> f32 {
    det_hypot_f32(x, y)
}

/// Deterministic, zero-`libm`, zero-FMA `exp2_f64(x) = exp_f64(x * LN_2)`.
#[inline]
pub fn exp2_f64(x: f64) -> f64 {
    det_exp2_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA signed cube root `cbrt_f64(x)`.
#[inline]
pub fn cbrt_f64(x: f64) -> f64 {
    det_cbrt_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA Gauss error function `erf_f64(x)` (A&S 7.1.26).
#[inline]
pub fn erf_f64(x: f64) -> f64 {
    det_erf_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA exact Gaussian Error Linear Unit `gelu_f64(x)`.
#[inline]
pub fn gelu_f64(x: f64) -> f64 {
    det_gelu_f64(x)
}

/// Deterministic zero-`libm`, zero-FMA `silu_f64(x) = x / (1 + exp(-x))` (Swish/SiLU).
#[inline]
pub fn silu_f64(x: f64) -> f64 {
    det_silu_f64(x)
}

/// Deterministic IEEE-754 `sign_f64(x)` (preserves ±0.0 and NaN).
#[inline]
pub fn sign_f64(x: f64) -> f64 {
    det_sign_f64(x)
}

/// Deterministic IEEE-754 `relu_f64(x) = max_f64(0.0, x)`.
#[inline]
pub fn relu_f64(x: f64) -> f64 {
    det_relu_f64(x)
}

/// Deterministic IEEE-754 `relu_f32(x) = max_f32(0.0, x)`.
#[inline]
pub fn relu_f32(x: f32) -> f32 {
    det_relu_f32(x)
}

/// Standalone Rust source for transpiled programs using `exp_f64` / `ln_f64`.
pub(crate) const RUNTIME_DET_MATH: &str = concat!("\n", include_str!("det_math/emitted.rs"));

// The same text as code of this crate: what the interpreter computes with is
// what a transpiled program gets. The four functions above that `ruchy
// replace` writes have a body of their own; a test holds them to the text.
include!("det_math/emitted.rs");

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions with a body of their own give the bits of the emitted.
    #[test]
    fn what_is_written_twice_is_the_same() {
        let mut given = vec![0.0, 5.0e-324, 1.0e-300, 1.0e-4, 0.5, 1.0, 1.5, 20.0];
        given.extend([709.0, 745.2, 1.0e300, f64::MAX, f64::INFINITY, f64::NAN]);
        given.extend(
            given
                .clone()
                .iter()
                .flat_map(|x| [x.next_up(), x.next_down()]),
        );
        given.extend(given.clone().iter().map(|x| -x));
        let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
        for &x in &given {
            assert!(same(tanh_f64(x), det_tanh_f64(x)), "tanh {x:?}");
            assert!(same(sigmoid_f64(x), det_sigmoid_f64(x)), "sigmoid {x:?}");
            for (y, z) in [(0.25, 3.0), (-1.0, 1.0), (x, 0.5), (0.5, x)] {
                assert!(
                    same(lerp_f64(x, y, z), det_lerp_f64(x, y, z)),
                    "lerp {x:?} {y:?} {z:?}"
                );
                assert!(
                    same(smoothstep_f64(y, z, x), det_smoothstep_f64(y, z, x)),
                    "smoothstep {y:?} {z:?} {x:?}"
                );
            }
        }
    }
}
