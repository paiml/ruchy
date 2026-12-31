//! On-demand Direct-WASM 1.0 deterministic zero-FMA `sin_f64` and `cos_f64` helpers.
//! Bit-identical to `src/det_math.rs::{sin_f64, cos_f64}` on every IEEE-754 input.

use super::steps::{below_zero, body, horner, minus_if, reduced, return_if};
use super::{f64c, i64c, lget, lset, ltee, F64, I32, I64};

/// Pure WASM 1.0 no-FMA `trig_core_f64(x: f64) -> f64` (`q_off = 0` for sin, `1` for cos).
pub(super) fn build_trig_helper_body(q_off: i64) -> Vec<u8> {
    // Param 0: x (f64)
    // Locals: f64 x 6 (1=ax, 2=scaled, 3=r, 4=r2, 5=p, 6=mag), i64 x 2 (7=k, 8=q)
    let (x, ax, scaled, r, r2, p, mag) = (0u32, 1u32, 2u32, 3u32, 4u32, 5u32, 6u32);
    let (k, q) = (7u32, 8u32);
    let mut c = Vec::new();

    // if x != x || x == +inf || x == -inf { return NaN; }
    lget(&mut c, x);
    lget(&mut c, x);
    c.push(0x62); // f64.ne
    lget(&mut c, x);
    f64c(&mut c, f64::INFINITY);
    c.push(0x61); // f64.eq
    c.push(0x72); // i32.or
    lget(&mut c, x);
    f64c(&mut c, f64::NEG_INFINITY);
    c.push(0x61); // f64.eq
    c.push(0x72); // i32.or
    return_if(&mut c, f64::NAN);

    // ax = if x < 0.0 { 0.0 - x } else { x }
    below_zero(&mut c, x);
    minus_if(&mut c, 0.0, x);
    ltee(&mut c, ax);
    f64c(&mut c, 1.0e15);
    c.push(0x66); // f64.ge
    return_if(&mut c, 0.0);

    // scaled = x * INV_HALF_PI
    lget(&mut c, x);
    f64c(&mut c, std::f64::consts::FRAC_2_PI);
    c.push(0xa2);
    ltee(&mut c, scaled);
    f64c(&mut c, 0.0);
    c.push(0x66); // f64.ge
    c.extend_from_slice(&[0x04, F64]);
    lget(&mut c, scaled);
    f64c(&mut c, 0.5);
    c.push(0xa0);
    c.push(0x05);
    lget(&mut c, scaled);
    f64c(&mut c, 0.5);
    c.push(0xa1);
    c.push(0x0b);
    c.push(0xb0); // i64.trunc_f64_s
    ltee(&mut c, k);
    c.push(0xb9); // f64.convert_i64_s -> kf on stack (save in scaled)
    lset(&mut c, scaled);

    // r = (x - kf * HALF_PI_HI) - kf * HALF_PI_LO
    reduced(
        &mut c,
        x,
        scaled,
        1.570_796_326_734_125_6,
        6.077_100_506_506_192e-11,
    );
    ltee(&mut c, r);
    lget(&mut c, r);
    c.push(0xa2);
    lset(&mut c, r2);

    // q = (k + q_off) & 3
    lget(&mut c, k);
    i64c(&mut c, q_off);
    c.push(0x7c); // i64.add
    i64c(&mut c, 3);
    c.push(0x83); // i64.and
    ltee(&mut c, q);
    i64c(&mut c, 1);
    c.push(0x83); // i64.and
    c.push(0x50); // i64.eqz
    c.extend_from_slice(&[0x04, F64]);

    // (q & 1) == 0 -> sin poly
    let others = [
        1.0 / 6_227_020_800.0,
        -1.0 / 39_916_800.0,
        1.0 / 362_880.0,
        -1.0 / 5_040.0,
        1.0 / 120.0,
        -1.0 / 6.0,
        1.0,
    ];
    horner(&mut c, p, r2, -1.0 / 1_307_674_368_000.0, &others);
    lget(&mut c, r);
    lget(&mut c, p);
    c.push(0xa2);

    c.push(0x05); // else -> cos poly
    let others = [
        1.0 / 479_001_600.0,
        -1.0 / 3_628_800.0,
        1.0 / 40_320.0,
        -1.0 / 720.0,
        1.0 / 24.0,
        -0.5,
    ];
    horner(&mut c, p, r2, -1.0 / 87_178_291_200.0, &others);
    lget(&mut c, p);
    lget(&mut c, r2);
    c.push(0xa2);
    f64c(&mut c, 1.0);
    c.push(0xa0);
    c.push(0x0b); // end if
    lset(&mut c, mag);

    // if q >= 2 { 0.0 - mag } else { mag }
    lget(&mut c, q);
    i64c(&mut c, 2);
    c.push(0x59); // i64.ge_s
    minus_if(&mut c, 0.0, mag);
    c.push(0x0b); // end func

    body(&[(6, F64), (2, I64)], &c)
}

/// Pure WASM 1.0 no-FMA `atan2_f64(y: f64, x: f64) -> f64` bit-identical to `src/det_math.rs::atan2_f64`.
pub(super) fn build_atan2_f64_helper_body() -> Vec<u8> {
    // Params: 0=y (f64), 1=x (f64)
    // Locals: f64 x 7 (2=ax, 3=ay, 4=t, 5=u, 6=u2, 7=p, 8=base), i32 x 2 (9=swap, 10=shifted)
    let (y, x, ax, ay, t, u, u2, p, base) = (0u32, 1u32, 2u32, 3u32, 4u32, 5u32, 6u32, 7u32, 8u32);
    let (swap, shifted) = (9u32, 10u32);
    let mut c = Vec::new();

    // if y != y || x != x { return NaN; }
    lget(&mut c, y);
    lget(&mut c, y);
    c.push(0x62);
    lget(&mut c, x);
    lget(&mut c, x);
    c.push(0x62);
    c.push(0x72);
    return_if(&mut c, f64::NAN);

    // if x == 0.0 && y == 0.0 { return 0.0; }
    lget(&mut c, x);
    f64c(&mut c, 0.0);
    c.push(0x61);
    lget(&mut c, y);
    f64c(&mut c, 0.0);
    c.push(0x61);
    c.push(0x71);
    return_if(&mut c, 0.0);

    // ax = if x < 0.0 { 0.0 - x } else { x }
    below_zero(&mut c, x);
    minus_if(&mut c, 0.0, x);
    lset(&mut c, ax);

    // ay = if y < 0.0 { 0.0 - y } else { y }
    below_zero(&mut c, y);
    minus_if(&mut c, 0.0, y);
    lset(&mut c, ay);

    // swap = ay > ax
    lget(&mut c, ay);
    lget(&mut c, ax);
    c.push(0x64); // f64.gt
    ltee(&mut c, swap);
    c.extend_from_slice(&[0x04, F64]);
    lget(&mut c, ax);
    lget(&mut c, ay);
    c.push(0xa3); // f64.div
    c.push(0x05);
    lget(&mut c, ay);
    lget(&mut c, ax);
    c.push(0xa3);
    c.push(0x0b);
    ltee(&mut c, t);

    // shifted = t > TAN_PI_12
    f64c(&mut c, 0.267_949_192_431_122_7);
    c.push(0x64);
    ltee(&mut c, shifted);
    c.extend_from_slice(&[0x04, F64]);
    lget(&mut c, t);
    f64c(&mut c, 1.732_050_807_568_877_2);
    c.push(0xa2);
    f64c(&mut c, 1.0);
    c.push(0xa1);
    lget(&mut c, t);
    f64c(&mut c, 1.732_050_807_568_877_2);
    c.push(0xa0);
    c.push(0xa3);
    c.push(0x05);
    lget(&mut c, t);
    c.push(0x0b);
    ltee(&mut c, u);
    lget(&mut c, u);
    c.push(0xa2);
    lset(&mut c, u2);

    // Degree-21 Horner polynomial
    let others = [
        -1.0 / 19.0,
        1.0 / 17.0,
        -1.0 / 15.0,
        1.0 / 13.0,
        -1.0 / 11.0,
        1.0 / 9.0,
        -1.0 / 7.0,
        1.0 / 5.0,
        -1.0 / 3.0,
        1.0,
    ];
    horner(&mut c, p, u2, 1.0 / 21.0, &others);
    lget(&mut c, u);
    lget(&mut c, p);
    c.push(0xa2);
    lset(&mut c, base);

    // if shifted { base += PI_6 }
    lget(&mut c, shifted);
    c.extend_from_slice(&[0x04, 0x40]);
    lget(&mut c, base);
    f64c(&mut c, std::f64::consts::FRAC_PI_6);
    c.push(0xa0);
    lset(&mut c, base);
    c.push(0x0b);

    // if swap { base = PI_2 - base }
    lget(&mut c, swap);
    c.extend_from_slice(&[0x04, 0x40]);
    f64c(&mut c, std::f64::consts::FRAC_PI_2);
    lget(&mut c, base);
    c.push(0xa1);
    lset(&mut c, base);
    c.push(0x0b);

    // a = if x < 0.0 { PI - base } else { base }
    below_zero(&mut c, x);
    minus_if(&mut c, std::f64::consts::PI, base);
    lset(&mut c, base);

    // if y < 0.0 { 0.0 - a } else { a }
    below_zero(&mut c, y);
    minus_if(&mut c, 0.0, base);
    c.push(0x0b);

    body(&[(7, F64), (2, I32)], &c)
}

/// Pure WASM 1.0 no-FMA `erf_f64(x: f64, exp_neg_x2: f64) -> f64` (A&S 7.1.26)
/// bit-identical to `src/det_math.rs::erf_f64`.
pub(super) fn build_erf_f64_helper_body() -> Vec<u8> {
    let mut c = Vec::new();
    // Locals: 0=x, 1=exp_neg_x2, 2=t
    c.push(1);
    c.push(1);
    c.push(F64);

    // if x == 0.0 { return x }
    c.extend_from_slice(&[0x20, 0]);
    f64c(&mut c, 0.0);
    c.push(0x61); // f64.eq
    c.extend_from_slice(&[0x04, F64]);
    c.extend_from_slice(&[0x20, 0]);
    c.push(0x05);

    // t = 1.0 / (1.0 + 0.3275911 * abs(x))
    f64c(&mut c, 1.0);
    f64c(&mut c, 1.0);
    f64c(&mut c, 0.3275911);
    c.extend_from_slice(&[0x20, 0, 0x99, 0xa2, 0xa0, 0xa3]);
    c.extend_from_slice(&[0x21, 2]); // local.set t

    // poly = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))))
    f64c(&mut c, 1.0);
    c.extend_from_slice(&[0x20, 2]);
    f64c(&mut c, 0.254829592);
    c.extend_from_slice(&[0x20, 2]);
    f64c(&mut c, -0.284496736);
    c.extend_from_slice(&[0x20, 2]);
    f64c(&mut c, 1.421413741);
    c.extend_from_slice(&[0x20, 2]);
    f64c(&mut c, -1.453152027);
    c.extend_from_slice(&[0x20, 2]);
    f64c(&mut c, 1.061405429);
    c.push(0xa2); // t * c5
    c.push(0xa0); // c4 + ...
    c.push(0xa2); // t * ...
    c.push(0xa0); // c3 + ...
    c.push(0xa2); // t * ...
    c.push(0xa0); // c2 + ...
    c.push(0xa2); // t * ...
    c.push(0xa0); // c1 + ...
    c.push(0xa2); // t * ...
    c.extend_from_slice(&[0x20, 1, 0xa2, 0xa1]); // 1.0 - poly * exp_neg_x2
    c.extend_from_slice(&[0x20, 0, 0xa6]); // copysign(..., x)
    c.push(0x0b); // end if
    c.push(0x0b); // end fn
    c
}

/// WASM 1.0 `fma_f32(a, b, c)`: `a * b + c` rounded once.
///
/// The product of two `f32` is exact as an `f64`. The sum is rounded to odd:
/// when it is not exact and its last bit is 0, it moves one step towards the
/// exact sum. An `f64` has more than two bits beyond an `f32`, so rounding
/// that to `f32` gives what one rounding of the exact sum gives.
pub(super) fn build_fma_f32_helper_body() -> Vec<u8> {
    // Parameters 0=a, 1=b, 2=c; locals 3=product, 4=c, 5=sum, 6=t, 7=error.
    let (product, addend, sum, t, error) = (3, 4, 5, 6, 7);
    let mut c = vec![1, 5, F64];
    // product = f64(a) * f64(b); addend = f64(c); sum = product + addend
    c.extend_from_slice(&[0x20, 0, 0xbb, 0x20, 1, 0xbb, 0xa2, 0x22, product]);
    c.extend_from_slice(&[0x20, 2, 0xbb, 0x22, addend, 0xa0, 0x22, sum]);
    // t = sum - product
    c.extend_from_slice(&[0x20, product, 0xa1, 0x21, t]);
    // error = (product - (sum - t)) + (addend - t), exact for finite values
    c.extend_from_slice(&[0x20, product, 0x20, sum, 0x20, t, 0xa1, 0xa1]);
    c.extend_from_slice(&[0x20, addend, 0x20, t, 0xa1, 0xa0, 0x21, error]);
    // if (error < 0 | error > 0) & last bit of sum is 0. A NaN is neither.
    c.extend_from_slice(&[0x20, error]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x63, 0x20, error]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x64, 0x72, 0x20, sum, 0xbd, 0xa7]);
    c.extend_from_slice(&[0x41, 1, 0x71, 0x45, 0x71, 0x04, 0x40]);
    // sum = bits(sum) + (1 if error and sum have one sign, else -1)
    c.extend_from_slice(&[0x20, sum, 0xbd, 0x42, 1, 0x42, 0x7f, 0x20, error]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x63, 0x20, sum]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x63, 0x46, 0x1b, 0x7c, 0xbf, 0x21, sum, 0x0b]);
    // f32(sum), with the one NaN
    c.extend_from_slice(&[0x20, sum, 0xb6, 0x43]);
    c.extend_from_slice(&f32::NAN.to_le_bytes());
    c.extend_from_slice(&[0x20, sum, 0x20, sum, 0x61, 0x1b, 0x0b]);
    c
}

/// WASM 1.0 `fma_f64(a, b, c)`: `a * b + c` rounded once (Dekker-Veltkamp
/// `TwoProd` + Knuth `TwoSum` + Boldo-Melquiond round-to-odd).
pub(super) fn build_fma_f64_helper_body() -> Vec<u8> {
    let (p, ah, al, bh, bl, e, s, t, u, w, r) = (3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13);
    let mut c = vec![1, 11, F64];
    // p = a * b; r = p + c; fast path for non-finite or zero operands.
    c.extend_from_slice(&[0x20, 0, 0x20, 1, 0xa2, 0x22, p, 0x20, 2, 0xa0, 0x21, r]);
    for &x in &[p, 2] {
        c.extend_from_slice(&[0x20, x, 0x20, x, 0xa1]);
        f64c(&mut c, 0.0);
        c.push(0x62);
    }
    c.push(0x72);
    for &x in &[0, 1, 2] {
        c.extend_from_slice(&[0x20, x]);
        f64c(&mut c, 0.0);
        c.extend_from_slice(&[0x61, 0x72]);
    }
    c.extend_from_slice(&[0x04, 0x40, 0x20, r]);
    f64c(&mut c, f64::NAN);
    c.extend_from_slice(&[0x20, r, 0x20, r, 0x61, 0x1b, 0x0f, 0x0b]);
    // Veltkamp split (2^27 + 1) and Dekker TwoProd: a * b = p + e.
    for (x, hi, lo) in [(0, ah, al), (1, bh, bl)] {
        c.extend_from_slice(&[0x20, x]);
        f64c(&mut c, 134_217_729.0);
        c.extend_from_slice(&[0xa2, 0x22, r, 0x20, r, 0x20, x, 0xa1, 0xa1, 0x21, hi]);
        c.extend_from_slice(&[0x20, x, 0x20, hi, 0xa1, 0x21, lo]);
    }
    c.extend_from_slice(&[0x20, ah, 0x20, bh, 0xa2, 0x20, p, 0xa1]);
    c.extend_from_slice(&[0x20, ah, 0x20, bl, 0xa2, 0xa0]);
    c.extend_from_slice(&[0x20, al, 0x20, bh, 0xa2, 0xa0]);
    c.extend_from_slice(&[0x20, al, 0x20, bl, 0xa2, 0xa0, 0x21, e]);
    // TwoSum(p, c) -> (s, t) and TwoSum(e, t) -> (u, w).
    for (x, y, sum, err) in [(p, 2, s, t), (e, t, u, w)] {
        c.extend_from_slice(&[0x20, x, 0x20, y, 0xa0, 0x22, sum, 0x20, x, 0xa1, 0x21, r]);
        c.extend_from_slice(&[0x20, x, 0x20, sum, 0x20, r, 0xa1, 0xa1]);
        c.extend_from_slice(&[0x20, y, 0x20, r, 0xa1, 0xa0, 0x21, err]);
    }
    // Round-to-odd on u using w, then return canon(s + u).
    c.extend_from_slice(&[0x20, w]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x63, 0x20, w]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x64, 0x72, 0x20, u, 0xbd, 0xa7, 0x41, 1, 0x71, 0x45, 0x71]);
    c.extend_from_slice(&[0x04, 0x40, 0x20, u, 0xbd, 0x42, 1, 0x42, 0x7f, 0x20, w]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x63, 0x20, u]);
    f64c(&mut c, 0.0);
    c.extend_from_slice(&[0x63, 0x46, 0x1b, 0x7c, 0xbf, 0x21, u, 0x0b]);
    c.extend_from_slice(&[0x20, s, 0x20, u, 0xa0, 0x22, r]);
    f64c(&mut c, f64::NAN);
    c.extend_from_slice(&[0x20, r, 0x20, r, 0x61, 0x1b, 0x0b]);
    c
}
