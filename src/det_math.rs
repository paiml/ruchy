//! Deterministic, zero-`libm`, zero-FMA IEEE-754 math (`exp_f64`, `ln_f64`,
//! `sqrt_f64`, `sqrt_f32`, `is_finite_f64`, `is_finite_f32`).
//!
//! Every operation uses only IEEE-754 `+`, `-`, `*`, `/`, `sqrt`, and bit-casts
//! so VM, x86-64 JIT, ARM64 JIT, Direct WASM, and transpiled Rust produce
//! bit-identical results across architectures.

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

/// Pure IEEE-754 no-FMA `exp(x)` via Cody-Waite range reduction + degree-11 Horner polynomial.
/// Relative error < 2e-15 over the full normal range; exact on NaN / +/-Inf / overflow / underflow.
pub fn exp_f64(x: f64) -> f64 {
    if x.is_nan() {
        return CANON_NAN_F64;
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941_2 {
        return 0.0;
    }
    const INV_LN2: f64 = std::f64::consts::LOG2_E;
    const LN2_HI: f64 = 0.693_147_180_369_123_8;
    const LN2_LO: f64 = 1.908_214_929_270_587_7e-10;
    let kf = (x * INV_LN2 + 0.5).floor();
    let k = kf as i64;
    let r = (x - kf * LN2_HI) - kf * LN2_LO;
    // Degree-11 Horner polynomial for exp(r) on |r| <= ln(2)/2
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
    if k >= -1022 {
        let scale = f64::from_bits(((k + 1023) as u64) << 52);
        canon_f64(p * scale)
    } else {
        let scale = f64::from_bits(((k + 1023 + 54) as u64) << 52);
        let unscale = f64::from_bits(((1023 - 54) as u64) << 52);
        canon_f64((p * scale) * unscale)
    }
}

/// Pure IEEE-754 no-FMA `ln(x)` via exponent extraction + odd-series Horner polynomial.
/// Relative error < 1e-14 over all positive finite `f64`.
pub fn ln_f64(mut x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return CANON_NAN_F64;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x == f64::INFINITY {
        return f64::INFINITY;
    }
    const LN2_HI: f64 = 0.693_147_180_369_123_8;
    const LN2_LO: f64 = 1.908_214_929_270_587_7e-10;
    const SQRT2: f64 = std::f64::consts::SQRT_2;
    let mut e: i64 = 0;
    let mut bits = x.to_bits();
    if (bits >> 52) == 0 {
        // Normalize subnormal
        x *= f64::from_bits((1023 + 54) << 52);
        e -= 54;
        bits = x.to_bits();
    }
    e += ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > SQRT2 {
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
    let ln_m = 2.0 * t * s;
    let ef = e as f64;
    canon_f64(ef * LN2_HI + (ef * LN2_LO + ln_m))
}

/// Deterministic, zero-`libm`, zero-FMA `sin_f64` / `cos_f64` core.
/// `q_off = 0` computes `sin(x)`, `q_off = 1` computes `cos(x)`.
/// Uses Cody-Waite range reduction mod `pi/2` and degree-15/14 Horner polynomials.
#[inline]
fn trig_core_f64(x: f64, q_off: i64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax >= 1.0e15 {
        return 0.0;
    }
    const INV_HALF_PI: f64 = std::f64::consts::FRAC_2_PI;
    const HALF_PI_HI: f64 = 1.570_796_326_734_125_6;
    const HALF_PI_LO: f64 = 6.077_100_506_506_192e-11;
    let scaled = x * INV_HALF_PI;
    let k = (if scaled >= 0.0 {
        scaled + 0.5
    } else {
        scaled - 0.5
    }) as i64;
    let kf = k as f64;
    let r = (x - kf * HALF_PI_HI) - kf * HALF_PI_LO;
    let r2 = r * r;
    let q = (k.wrapping_add(q_off)) & 3;
    let mag = if (q & 1) == 0 {
        let mut p = -1.0 / 1_307_674_368_000.0;
        p = p * r2 + 1.0 / 6_227_020_800.0;
        p = p * r2 - 1.0 / 39_916_800.0;
        p = p * r2 + 1.0 / 362_880.0;
        p = p * r2 - 1.0 / 5_040.0;
        p = p * r2 + 1.0 / 120.0;
        p = p * r2 - 1.0 / 6.0;
        p = p * r2 + 1.0;
        r * p
    } else {
        let mut p = -1.0 / 87_178_291_200.0;
        p = p * r2 + 1.0 / 479_001_600.0;
        p = p * r2 - 1.0 / 3_628_800.0;
        p = p * r2 + 1.0 / 40_320.0;
        p = p * r2 - 1.0 / 720.0;
        p = p * r2 + 1.0 / 24.0;
        p = p * r2 - 0.5;
        p * r2 + 1.0
    };
    if q >= 2 {
        0.0 - mag
    } else {
        mag
    }
}

/// Deterministic, zero-`libm`, zero-FMA `sin_f64(x)`.
pub fn sin_f64(x: f64) -> f64 {
    trig_core_f64(x, 0)
}

/// Deterministic, zero-`libm`, zero-FMA `cos_f64(x)`.
pub fn cos_f64(x: f64) -> f64 {
    trig_core_f64(x, 1)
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
    if y.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ax = if x < 0.0 { 0.0 - x } else { x };
    let ay = if y < 0.0 { 0.0 - y } else { y };
    let swap = ay > ax;
    let t = if swap { ax / ay } else { ay / ax };
    const TAN_PI_12: f64 = 0.267_949_192_431_122_7;
    const SQRT3: f64 = 1.732_050_807_568_877_2;
    const PI_6: f64 = std::f64::consts::FRAC_PI_6;
    const PI_2: f64 = std::f64::consts::FRAC_PI_2;
    const PI: f64 = std::f64::consts::PI;
    let shifted = t > TAN_PI_12;
    let u = if shifted {
        (t * SQRT3 - 1.0) / (t + SQRT3)
    } else {
        t
    };
    let u2 = u * u;
    let mut p = 1.0 / 21.0;
    p = p * u2 - 1.0 / 19.0;
    p = p * u2 + 1.0 / 17.0;
    p = p * u2 - 1.0 / 15.0;
    p = p * u2 + 1.0 / 13.0;
    p = p * u2 - 1.0 / 11.0;
    p = p * u2 + 1.0 / 9.0;
    p = p * u2 - 1.0 / 7.0;
    p = p * u2 + 1.0 / 5.0;
    p = p * u2 - 1.0 / 3.0;
    p = p * u2 + 1.0;
    let mut base = u * p;
    if shifted {
        base += PI_6;
    }
    if swap {
        base = PI_2 - base;
    }
    let a = if x < 0.0 { PI - base } else { base };
    if y < 0.0 {
        0.0 - a
    } else {
        a
    }
}

/// Deterministic, zero-`libm`, zero-FMA `pow_f64(base, exp)`.
/// Exact 0-ULP bit-identical across VM, JIT, Direct WASM, and Rust.
pub fn pow_f64(base: f64, exp: f64) -> f64 {
    if exp == 0.0 || base == 1.0 {
        return 1.0;
    }
    if base.is_nan() || exp.is_nan() {
        return f64::NAN;
    }
    if base == 0.0 {
        return if exp > 0.0 { 0.0 } else { f64::INFINITY };
    }
    if base < 0.0 {
        return f64::NAN;
    }
    exp_f64(exp * ln_f64(base))
}

/// Deterministic IEEE-754-2019 `min_f64(a, b)` bit-identical to WASM 1.0 `f64.min` (`0xa4`).
pub fn min_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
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

/// Deterministic IEEE-754-2019 `max_f64(a, b)` bit-identical to WASM 1.0 `f64.max` (`0xa5`).
pub fn max_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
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

/// Deterministic, zero-`libm`, zero-FMA `atan_f64(x)` via `atan2_f64(x, 1.0)`.
#[inline]
pub fn atan_f64(x: f64) -> f64 {
    atan2_f64(x, 1.0)
}

/// Deterministic, zero-`libm`, zero-FMA `asin_f64(x)` via `atan2_f64(x, sqrt(1 - x^2))`.
#[inline]
pub fn asin_f64(x: f64) -> f64 {
    atan2_f64(x, (1.0 - x * x).sqrt())
}

/// Deterministic, zero-`libm`, zero-FMA `acos_f64(x)` via `atan2_f64(sqrt(1 - x^2), x)`.
#[inline]
pub fn acos_f64(x: f64) -> f64 {
    atan2_f64((1.0 - x * x).sqrt(), x)
}

/// Deterministic, zero-`libm`, zero-FMA `sinh_f64(x)` via `0.5 * (exp(x) - exp(-x))`.
#[inline]
pub fn sinh_f64(x: f64) -> f64 {
    if x == 0.0 {
        return x;
    }
    0.5 * (exp_f64(x) - exp_f64(-x))
}

/// Deterministic, zero-`libm`, zero-FMA `cosh_f64(x)` via `0.5 * (exp(x) + exp(-x))`.
#[inline]
pub fn cosh_f64(x: f64) -> f64 {
    0.5 * (exp_f64(x) + exp_f64(-x))
}

/// Deterministic, zero-`libm`, zero-FMA `log2_f64(x)` via `ln_f64(x) * LOG2_E`.
#[inline]
pub fn log2_f64(x: f64) -> f64 {
    ln_f64(x) * std::f64::consts::LOG2_E
}

/// Deterministic, zero-`libm`, zero-FMA `log10_f64(x)` via `ln_f64(x) * LOG10_E`.
#[inline]
pub fn log10_f64(x: f64) -> f64 {
    ln_f64(x) * std::f64::consts::LOG10_E
}

/// Deterministic, zero-`libm`, zero-FMA `tan_f64(x)` via `sin_f64(x) / cos_f64(x)`.
#[inline]
pub fn tan_f64(x: f64) -> f64 {
    sin_f64(x) / cos_f64(x)
}

/// Deterministic, zero-`libm`, zero-FMA `hypot_f64(x, y)` via `sqrt(x*x + y*y)`.
#[inline]
pub fn hypot_f64(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

/// Deterministic, zero-`libm`, zero-FMA `expm1_f64(x)` with small-x Taylor branch.
#[inline]
pub fn expm1_f64(x: f64) -> f64 {
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax < 1.0e-4 {
        return x * (1.0 + x * (0.5 + x * (1.0 / 6.0)));
    }
    exp_f64(x) - 1.0
}

/// Deterministic, zero-`libm`, zero-FMA `ln1p_f64(x)` with small-x Taylor branch.
#[inline]
pub fn ln1p_f64(x: f64) -> f64 {
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax < 1.0e-4 {
        return x * (1.0 - x * (0.5 - x * (1.0 / 3.0)));
    }
    ln_f64(1.0 + x)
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
    if x > 20.0 {
        return x;
    }
    ln_f64(1.0 + exp_f64(x))
}

/// Deterministic IEEE-754 `clamp_f64(x, lo, hi) = min(hi, max(lo, x))`.
#[inline]
pub fn clamp_f64(x: f64, lo: f64, hi: f64) -> f64 {
    min_f64(hi, max_f64(lo, x))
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
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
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
/// Deterministic IEEE-754-2019 / WASM `f32.max` (NaN-propagating, +0.0 > -0.0).
#[inline]
pub fn max_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        return f32::NAN;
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
    min_f32(hi, max_f32(lo, x))
}
/// Deterministic zero-FMA `lerp_f32(a, b, t) = a + (b - a) * t`.
#[inline]
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// `a * b + c`, rounded once.
#[inline]
pub fn fma_f32(a: f32, b: f32, c: f32) -> f32 {
    a.mul_add(b, c)
}
/// Deterministic zero-FMA Hermite `smoothstep_f32(e0, e1, x)`.
#[inline]
pub fn smoothstep_f32(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp_f32((x - e0) / (e1 - e0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Deterministic zero-FMA `hypot_f32(x, y) = sqrt(x*x + y*y)`.
#[inline]
pub fn hypot_f32(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Deterministic, zero-`libm`, zero-FMA `exp2_f64(x) = exp_f64(x * LN_2)`.
#[inline]
pub fn exp2_f64(x: f64) -> f64 {
    exp_f64(x * std::f64::consts::LN_2)
}

/// Deterministic, zero-`libm`, zero-FMA signed cube root `cbrt_f64(x)`.
#[inline]
pub fn cbrt_f64(x: f64) -> f64 {
    if x == 0.0 {
        return x;
    }
    exp_f64(ln_f64(x.abs()) * (1.0 / 3.0)).copysign(x)
}

/// Deterministic, zero-`libm`, zero-FMA Gauss error function `erf_f64(x)` (A&S 7.1.26).
#[inline]
pub fn erf_f64(x: f64) -> f64 {
    if x == 0.0 {
        return x;
    }
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let poly = t
        * (0.254829592
            + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    (1.0 - poly * exp_f64(0.0 - ax * ax)).copysign(x)
}

/// Deterministic, zero-`libm`, zero-FMA exact Gaussian Error Linear Unit `gelu_f64(x)`.
#[inline]
pub fn gelu_f64(x: f64) -> f64 {
    let z = x * std::f64::consts::FRAC_1_SQRT_2;
    0.5 * x * (1.0 + erf_f64(z))
}

/// Deterministic zero-`libm`, zero-FMA `silu_f64(x) = x / (1 + exp(-x))` (Swish/SiLU).
#[inline]
pub fn silu_f64(x: f64) -> f64 {
    x / (1.0 + exp_f64(0.0 - x))
}

/// Deterministic IEEE-754 `sign_f64(x)` (preserves ±0.0 and NaN).
#[inline]
pub fn sign_f64(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        x
    } else {
        1.0_f64.copysign(x)
    }
}

/// Deterministic IEEE-754 `relu_f64(x) = max_f64(0.0, x)`.
#[inline]
pub fn relu_f64(x: f64) -> f64 {
    max_f64(0.0, x)
}

/// Deterministic IEEE-754 `relu_f32(x) = max_f32(0.0, x)`.
#[inline]
pub fn relu_f32(x: f32) -> f32 {
    max_f32(0.0, x)
}

/// Standalone Rust source for transpiled programs using `exp_f64` / `ln_f64`.
pub(crate) const RUNTIME_DET_MATH: &str = r##"
fn det_exp_f64(x: f64) -> f64 {
    if x.is_nan() { return f64::from_bits(0x7ff8_0000_0000_0000); }
    if x > 709.782_712_893_384 { return f64::INFINITY; }
    if x < -745.133_219_101_941_2 { return 0.0; }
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
        p * f64::from_bits(((k + 1023) as u64) << 52)
    } else {
        (p * f64::from_bits(((k + 1023 + 54) as u64) << 52)) * f64::from_bits(((1023 - 54) as u64) << 52)
    };
    if out.is_nan() { f64::from_bits(0x7ff8_0000_0000_0000) } else { out }
}

fn det_ln_f64(mut x: f64) -> f64 {
    if x.is_nan() || x < 0.0 { return f64::from_bits(0x7ff8_0000_0000_0000); }
    if x == 0.0 { return f64::NEG_INFINITY; }
    if x == f64::INFINITY { return f64::INFINITY; }
    let mut e: i64 = 0;
    let mut bits = x.to_bits();
    if (bits >> 52) == 0 {
        x *= f64::from_bits((1023 + 54) << 52);
        e -= 54;
        bits = x.to_bits();
    }
    e += ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > 1.414_213_562_373_095_1 { m *= 0.5; e += 1; }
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
    if out.is_nan() { f64::from_bits(0x7ff8_0000_0000_0000) } else { out }
}

fn det_trig_core_f64(x: f64, q_off: i64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax >= 1.0e15 {
        return 0.0;
    }
    const INV_HALF_PI: f64 = std::f64::consts::FRAC_2_PI;
    const HALF_PI_HI: f64 = 1.570_796_326_734_125_6;
    const HALF_PI_LO: f64 = 6.077_100_506_506_192e-11;
    let scaled = x * INV_HALF_PI;
    let k = (if scaled >= 0.0 { scaled + 0.5 } else { scaled - 0.5 }) as i64;
    let kf = k as f64;
    let r = (x - kf * HALF_PI_HI) - kf * HALF_PI_LO;
    let r2 = r * r;
    let q = (k.wrapping_add(q_off)) & 3;
    let mag = if (q & 1) == 0 {
        let mut p = -1.0 / 1_307_674_368_000.0;
        p = p * r2 + 1.0 / 6_227_020_800.0;
        p = p * r2 - 1.0 / 39_916_800.0;
        p = p * r2 + 1.0 / 362_880.0;
        p = p * r2 - 1.0 / 5_040.0;
        p = p * r2 + 1.0 / 120.0;
        p = p * r2 - 1.0 / 6.0;
        p = p * r2 + 1.0;
        r * p
    } else {
        let mut p = -1.0 / 87_178_291_200.0;
        p = p * r2 + 1.0 / 479_001_600.0;
        p = p * r2 - 1.0 / 3_628_800.0;
        p = p * r2 + 1.0 / 40_320.0;
        p = p * r2 - 1.0 / 720.0;
        p = p * r2 + 1.0 / 24.0;
        p = p * r2 - 0.5;
        p * r2 + 1.0
    };
    if q >= 2 { 0.0 - mag } else { mag }
}
fn det_sin_f64(x: f64) -> f64 { det_trig_core_f64(x, 0) }
fn det_cos_f64(x: f64) -> f64 { det_trig_core_f64(x, 1) }
fn det_tanh_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x >= 20.0 {
        return 1.0;
    }
    if x <= -20.0 {
        return -1.0;
    }
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax < 1.0e-4 {
        return x * (1.0 - x * x * (1.0 / 3.0));
    }
    let e = det_exp_f64(2.0 * x);
    (e - 1.0) / (e + 1.0)
}
fn det_atan2_f64(y: f64, x: f64) -> f64 {
    if y.is_nan() || x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ax = if x < 0.0 { 0.0 - x } else { x };
    let ay = if y < 0.0 { 0.0 - y } else { y };
    let swap = ay > ax;
    let t = if swap { ax / ay } else { ay / ax };
    const TAN_PI_12: f64 = 0.267_949_192_431_122_7;
    const SQRT3: f64 = 1.732_050_807_568_877_2;
    const PI_6: f64 = std::f64::consts::FRAC_PI_6;
    const PI_2: f64 = std::f64::consts::FRAC_PI_2;
    const PI: f64 = std::f64::consts::PI;
    let shifted = t > TAN_PI_12;
    let u = if shifted {
        (t * SQRT3 - 1.0) / (t + SQRT3)
    } else {
        t
    };
    let u2 = u * u;
    let mut p = 1.0 / 21.0;
    p = p * u2 - 1.0 / 19.0;
    p = p * u2 + 1.0 / 17.0;
    p = p * u2 - 1.0 / 15.0;
    p = p * u2 + 1.0 / 13.0;
    p = p * u2 - 1.0 / 11.0;
    p = p * u2 + 1.0 / 9.0;
    p = p * u2 - 1.0 / 7.0;
    p = p * u2 + 1.0 / 5.0;
    p = p * u2 - 1.0 / 3.0;
    p = p * u2 + 1.0;
    let mut base = u * p;
    if shifted {
        base += PI_6;
    }
    if swap {
        base = PI_2 - base;
    }
    let a = if x < 0.0 { PI - base } else { base };
    if y < 0.0 { 0.0 - a } else { a }
}
fn det_pow_f64(base: f64, exp: f64) -> f64 {
    if exp == 0.0 || base == 1.0 {
        return 1.0;
    }
    if base.is_nan() || exp.is_nan() {
        return f64::NAN;
    }
    if base == 0.0 {
        return if exp > 0.0 { 0.0 } else { f64::INFINITY };
    }
    if base < 0.0 {
        return f64::NAN;
    }
    det_exp_f64(exp * det_ln_f64(base))
}
fn det_min_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { return f64::NAN; }
    if a < b { a } else if b < a { b } else if a.is_sign_negative() { a } else { b }
}
fn det_max_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { return f64::NAN; }
    if a > b { a } else if b > a { b } else if a.is_sign_positive() { a } else { b }
}
fn det_atan_f64(x: f64) -> f64 { det_atan2_f64(x, 1.0) }
fn det_asin_f64(x: f64) -> f64 { det_atan2_f64(x, (1.0 - x * x).sqrt()) }
fn det_acos_f64(x: f64) -> f64 { det_atan2_f64((1.0 - x * x).sqrt(), x) }
fn det_sinh_f64(x: f64) -> f64 { if x == 0.0 { x } else { 0.5 * (det_exp_f64(x) - det_exp_f64(-x)) } }
fn det_cosh_f64(x: f64) -> f64 { 0.5 * (det_exp_f64(x) + det_exp_f64(-x)) }
fn det_log2_f64(x: f64) -> f64 { det_ln_f64(x) * std::f64::consts::LOG2_E }
fn det_log10_f64(x: f64) -> f64 { det_ln_f64(x) * std::f64::consts::LOG10_E }
fn det_tan_f64(x: f64) -> f64 { det_sin_f64(x) / det_cos_f64(x) }
fn det_hypot_f64(x: f64, y: f64) -> f64 { (x * x + y * y).sqrt() }
fn det_expm1_f64(x: f64) -> f64 {
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax < 1.0e-4 { return x * (1.0 + x * (0.5 + x * (1.0 / 6.0))); }
    det_exp_f64(x) - 1.0
}
fn det_ln1p_f64(x: f64) -> f64 {
    let ax = if x < 0.0 { 0.0 - x } else { x };
    if ax < 1.0e-4 { return x * (1.0 - x * (0.5 - x * (1.0 / 3.0))); }
    det_ln_f64(1.0 + x)
}
fn det_sigmoid_f64(x: f64) -> f64 { 1.0 / (1.0 + det_exp_f64(0.0 - x)) }
fn det_softplus_f64(x: f64) -> f64 { if x > 20.0 { x } else { det_ln_f64(1.0 + det_exp_f64(x)) } }
fn det_clamp_f64(x: f64, lo: f64, hi: f64) -> f64 { det_min_f64(hi, det_max_f64(lo, x)) }
fn det_lerp_f64(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
fn det_smoothstep_f64(e0: f64, e1: f64, x: f64) -> f64 {
    let t = det_clamp_f64((x - e0) / (e1 - e0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn det_min_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() { return f32::NAN; }
    if a < b { a } else if b < a { b } else if a.is_sign_negative() { a } else { b }
}
fn det_max_f32(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() { return f32::NAN; }
    if a > b { a } else if b > a { b } else if a.is_sign_positive() { a } else { b }
}
fn det_clamp_f32(x: f32, lo: f32, hi: f32) -> f32 { det_min_f32(hi, det_max_f32(lo, x)) }
fn det_lerp_f32(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn det_fma_f32(a: f32, b: f32, c: f32) -> f32 { a.mul_add(b, c) }
fn det_smoothstep_f32(e0: f32, e1: f32, x: f32) -> f32 {
    let t = det_clamp_f32((x - e0) / (e1 - e0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn det_hypot_f32(x: f32, y: f32) -> f32 { (x * x + y * y).sqrt() }
fn det_exp2_f64(x: f64) -> f64 { det_exp_f64(x * std::f64::consts::LN_2) }
fn det_cbrt_f64(x: f64) -> f64 { if x == 0.0 { x } else { det_exp_f64(det_ln_f64(x.abs()) * (1.0 / 3.0)).copysign(x) } }
fn det_erf_f64(x: f64) -> f64 {
    if x == 0.0 { return x; }
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let poly = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    (1.0 - poly * det_exp_f64(0.0 - ax * ax)).copysign(x)
}
fn det_gelu_f64(x: f64) -> f64 {
    let z = x * std::f64::consts::FRAC_1_SQRT_2;
    0.5 * x * (1.0 + det_erf_f64(z))
}
fn det_silu_f64(x: f64) -> f64 { x / (1.0 + det_exp_f64(0.0 - x)) }
fn det_sign_f64(x: f64) -> f64 { if x == 0.0 || x.is_nan() { x } else { 1.0_f64.copysign(x) } }
fn det_relu_f64(x: f64) -> f64 { det_max_f64(0.0, x) }
fn det_relu_f32(x: f32) -> f32 { det_max_f32(0.0, x) }
"##;
