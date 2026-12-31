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

/// WASM 1.0 exact IEEE-754 `fma_f64(a, b, c)`: `a * b + c` rounded once
/// via exact 128-bit integer mantissa arithmetic and round-to-nearest-even.
pub(super) fn build_fma_f64_helper_body() -> Vec<u8> {
    // Params: 0=a, 1=b, 2=c (f64).
    // Locals: 20 x i64 (3..=22), 1 x f64 (23=rf).
    let (ua, ub, uc, ea, eb, ec, ma, mb, mc) = (3, 4, 5, 6, 7, 8, 9, 10, 11);
    let (sp, sc, ep, hi, lo, chi, clo) = (12, 13, 14, 15, 16, 17, 18);
    let (t0, t1, t2, t3, rf) = (19, 20, 21, 22, 23);
    let mut c = vec![2, 20, I64, 1, F64];
    // Unpack bits and biased exponents.
    for (p, u, e) in [(0, ua, ea), (1, ub, eb), (2, uc, ec)] {
        lget(&mut c, p);
        c.push(0xbd); // i64.reinterpret_f64
        ltee(&mut c, u);
        i64c(&mut c, 52);
        c.push(0x88); // i64.shr_u
        i64c(&mut c, 0x7ff);
        c.push(0x83); // i64.and
        lset(&mut c, e);
    }
    // Special path: NaN/Inf in a or b -> canonicalized a * b + c;
    // finite a and b with NaN/Inf in c -> canonicalized c (avoids finite a*b
    // overflowing to opposite-sign Inf and cancelling c to NaN).
    for &e in &[ea, eb] {
        lget(&mut c, e);
        i64c(&mut c, 0x7ff);
        c.push(0x51); // i64.eq
    }
    c.extend_from_slice(&[0x72, 0x04, 0x40]);
    lget(&mut c, 0);
    lget(&mut c, 1);
    c.push(0xa2);
    lget(&mut c, 2);
    c.push(0xa0);
    ltee(&mut c, rf);
    f64c(&mut c, f64::NAN);
    lget(&mut c, rf);
    lget(&mut c, rf);
    c.extend_from_slice(&[0x61, 0x1b, 0x0f, 0x0b]);
    lget(&mut c, ec);
    i64c(&mut c, 0x7ff);
    c.extend_from_slice(&[0x51, 0x04, 0x40]);
    lget(&mut c, 2);
    f64c(&mut c, f64::NAN);
    lget(&mut c, 2);
    lget(&mut c, 2);
    c.extend_from_slice(&[0x61, 0x1b, 0x0f, 0x0b]);
    // Finite zero fast paths: a==0 || b==0 -> a*b+c; else c==0 -> a*b (keeps sign).
    for &u in &[ua, ub] {
        lget(&mut c, u);
        i64c(&mut c, i64::MAX);
        c.extend_from_slice(&[0x83, 0x50]); // (u & i64::MAX) == 0
    }
    c.extend_from_slice(&[0x72, 0x04, 0x40]);
    lget(&mut c, 0);
    lget(&mut c, 1);
    c.push(0xa2);
    lget(&mut c, 2);
    c.extend_from_slice(&[0xa0, 0x0f, 0x0b]);
    lget(&mut c, uc);
    i64c(&mut c, i64::MAX);
    c.extend_from_slice(&[0x83, 0x50, 0x04, 0x40]);
    lget(&mut c, 0);
    lget(&mut c, 1);
    c.extend_from_slice(&[0xa2, 0x0f, 0x0b]);
    emit_fma_f64_mul(
        &mut c,
        [ua, ub, uc],
        [ea, eb, ec],
        [ma, mb, mc],
        [sp, ep, hi, lo, chi, clo, t0, t1, t2, t3],
    );
    emit_fma_f64_align_add(
        &mut c,
        [uc, ec, mc, sp, sc, ep, hi, lo, chi, clo, t0, t1, t2],
    );
    emit_fma_f64_round(&mut c, [sp, ep, hi, lo, t0, t1, t2, t3]);
    c.push(0x0b);
    c
}

/// Normalize finite non-zero `a, b, c` and compute exact 128-bit product `(sp, ep, hi, lo)`.
fn emit_fma_f64_mul(c: &mut Vec<u8>, u: [u32; 3], e: [u32; 3], m: [u32; 3], r: [u32; 10]) {
    let [sp, ep, hi, lo, chi, clo, t0, t1, t2, t3] = r;
    for i in 0..3 {
        lget(c, u[i]);
        i64c(c, 0x000f_ffff_ffff_ffff);
        c.push(0x83);
        lset(c, m[i]);
        lget(c, e[i]);
        c.extend_from_slice(&[0x50, 0x04, 0x40]); // if e == 0 (subnormal)
        lget(c, m[i]);
        c.push(0x79); // i64.clz
        i64c(c, 11);
        c.push(0x7d);
        ltee(c, t0);
        lget(c, m[i]);
        lget(c, t0);
        c.push(0x86); // m <<= lz
        lset(c, m[i]);
        i64c(c, 1);
        lget(c, t0);
        c.push(0x7d);
        lset(c, e[i]); // e = 1 - lz
        c.extend_from_slice(&[0x1a, 0x05]); // drop tee, else
        lget(c, m[i]);
        i64c(c, 1_i64 << 52);
        c.push(0x84);
        lset(c, m[i]);
        c.push(0x0b);
    }
    // sp = (ua ^ ub) & i64::MIN; ep = ea + eb - 1023
    lget(c, u[0]);
    lget(c, u[1]);
    c.push(0x85);
    i64c(c, i64::MIN);
    c.push(0x83);
    lset(c, sp);
    lget(c, e[0]);
    lget(c, e[1]);
    c.push(0x7c);
    i64c(c, 1023);
    c.push(0x7d);
    lset(c, ep);
    // 53x53 -> 106-bit product via 32-bit halves.
    for (src, lo32, hi32) in [(m[0], t0, t1), (m[1], t2, t3)] {
        lget(c, src);
        i64c(c, 0xffff_ffff);
        c.push(0x83);
        lset(c, lo32);
        lget(c, src);
        i64c(c, 32);
        c.push(0x88);
        lset(c, hi32);
    }
    for (x, y, dst) in [(t0, t2, lo), (t1, t3, hi), (t0, t3, chi), (t1, t2, clo)] {
        lget(c, x);
        lget(c, y);
        c.push(0x7e);
        lset(c, dst);
    }
    // mid = (p00 >> 32) + (p01 & mask) + (p10 & mask)
    lget(c, lo);
    i64c(c, 32);
    c.push(0x88);
    for &p in &[chi, clo] {
        lget(c, p);
        i64c(c, 0xffff_ffff);
        c.extend_from_slice(&[0x83, 0x7c]);
    }
    lset(c, t0);
    lget(c, lo);
    i64c(c, 0xffff_ffff);
    c.push(0x83);
    lget(c, t0);
    i64c(c, 32);
    c.extend_from_slice(&[0x86, 0x84]);
    lset(c, lo);
    lget(c, hi);
    for &p in &[chi, clo, t0] {
        lget(c, p);
        i64c(c, 32);
        c.extend_from_slice(&[0x88, 0x7c]);
    }
    lset(c, hi);
    // Normalize (hi, lo) so bit 62 of hi is 1.
    lget(c, hi);
    i64c(c, 1_i64 << 41);
    c.extend_from_slice(&[0x5a, 0x04, 0x40]); // if hi >=u 2^41
    lget(c, ep);
    i64c(c, 1);
    c.push(0x7c);
    lset(c, ep);
    emit_shl128(c, hi, lo, 21);
    c.push(0x05);
    emit_shl128(c, hi, lo, 22);
    c.push(0x0b);
}

fn emit_shl128(c: &mut Vec<u8>, hi: u32, lo: u32, k: i64) {
    lget(c, hi);
    i64c(c, k);
    c.push(0x86);
    lget(c, lo);
    i64c(c, 64 - k);
    c.extend_from_slice(&[0x88, 0x84]);
    lset(c, hi);
    lget(c, lo);
    i64c(c, k);
    c.push(0x86);
    lset(c, lo);
}

/// Align `c` with `(sp, ep, hi, lo)`, add/sub, and renormalize so bit 62 of `hi` is 1.
fn emit_fma_f64_align_add(c: &mut Vec<u8>, r: [u32; 13]) {
    let [uc, ec, mc, sp, sc, ep, hi, lo, chi, clo, t0, t1, t2] = r;
    lget(c, uc);
    i64c(c, i64::MIN);
    c.push(0x83);
    lset(c, sc);
    lget(c, mc);
    i64c(c, 10);
    c.push(0x86);
    lset(c, chi);
    i64c(c, 0);
    lset(c, clo);
    // Swap if |a*b| < |c|.
    lget(c, ep);
    lget(c, ec);
    c.push(0x53); // ep <s ec
    lget(c, ep);
    lget(c, ec);
    c.push(0x51);
    lget(c, hi);
    lget(c, chi);
    c.push(0x54); // hi <u chi
    lget(c, hi);
    lget(c, chi);
    c.push(0x51);
    lget(c, lo);
    lget(c, clo);
    c.extend_from_slice(&[0x54, 0x71, 0x72, 0x71, 0x72, 0x04, 0x40]);
    for (x, y) in [(ep, ec), (sp, sc), (hi, chi), (lo, clo)] {
        lget(c, x);
        lset(c, t0);
        lget(c, y);
        lset(c, x);
        lget(c, t0);
        lset(c, y);
    }
    c.push(0x0b);
    // diff = ep - ec >= 0; shift (chi, clo) right by diff with sticky bit.
    lget(c, ep);
    lget(c, ec);
    c.push(0x7d);
    ltee(c, t0);
    i64c(c, 128);
    c.extend_from_slice(&[0x59, 0x04, 0x40]); // diff >= 128
    i64c(c, 0);
    lset(c, chi);
    i64c(c, 1);
    lset(c, clo);
    c.push(0x05);
    lget(c, t0);
    i64c(c, 64);
    c.extend_from_slice(&[0x59, 0x04, 0x40]); // 64 <= diff < 128
    lget(c, t0);
    i64c(c, 64);
    c.push(0x7d);
    lset(c, t1);
    lget(c, clo);
    i64c(c, 0);
    c.extend_from_slice(&[0x52, 0xad]);
    lset(c, t2);
    lget(c, t1);
    i64c(c, 0);
    c.extend_from_slice(&[0x55, 0x04, 0x40]); // if s > 0
    lget(c, t2);
    lget(c, chi);
    i64c(c, 64);
    lget(c, t1);
    c.extend_from_slice(&[0x7d, 0x86]);
    i64c(c, 0);
    c.extend_from_slice(&[0x52, 0xad, 0x84]);
    lset(c, t2);
    c.push(0x0b);
    lget(c, chi);
    lget(c, t1);
    c.push(0x88);
    lget(c, t2);
    c.push(0x84);
    lset(c, clo);
    i64c(c, 0);
    lset(c, chi);
    c.push(0x05);
    lget(c, t0);
    i64c(c, 0);
    c.extend_from_slice(&[0x55, 0x04, 0x40]); // 1 <= diff < 64
    i64c(c, 64);
    lget(c, t0);
    c.push(0x7d);
    lset(c, t1);
    lget(c, clo);
    lget(c, t1);
    c.push(0x86);
    i64c(c, 0);
    c.extend_from_slice(&[0x52, 0xad]);
    lset(c, t2);
    lget(c, chi);
    lget(c, t1);
    c.push(0x86);
    lget(c, clo);
    lget(c, t0);
    c.extend_from_slice(&[0x88, 0x84]);
    lget(c, t2);
    c.push(0x84);
    lset(c, clo);
    lget(c, chi);
    lget(c, t0);
    c.push(0x88);
    lset(c, chi);
    c.extend_from_slice(&[0x0b, 0x0b, 0x0b]);
    // Same sign -> add; opposite sign -> subtract & renormalize.
    lget(c, sp);
    lget(c, sc);
    c.extend_from_slice(&[0x51, 0x04, 0x40]);
    lget(c, lo);
    lget(c, clo);
    c.push(0x7c);
    ltee(c, t0);
    lget(c, lo);
    c.extend_from_slice(&[0x54, 0xad]); // carry
    lget(c, hi);
    lget(c, chi);
    c.extend_from_slice(&[0x7c, 0x7c]);
    lset(c, hi);
    lget(c, t0);
    lset(c, lo);
    lget(c, hi);
    i64c(c, 0);
    c.extend_from_slice(&[0x53, 0x04, 0x40]); // bit 63 set
    lget(c, hi);
    i64c(c, 63);
    c.push(0x86);
    lget(c, lo);
    i64c(c, 1);
    c.extend_from_slice(&[0x88, 0x84]);
    lget(c, lo);
    i64c(c, 1);
    c.extend_from_slice(&[0x83, 0x84]);
    lset(c, lo);
    lget(c, hi);
    i64c(c, 1);
    c.push(0x88);
    lset(c, hi);
    lget(c, ep);
    i64c(c, 1);
    c.push(0x7c);
    lset(c, ep);
    c.extend_from_slice(&[0x0b, 0x05]);
    lget(c, lo);
    lget(c, clo);
    c.extend_from_slice(&[0x54, 0xad]);
    lset(c, t0);
    lget(c, lo);
    lget(c, clo);
    c.push(0x7d);
    lset(c, lo);
    lget(c, hi);
    lget(c, chi);
    c.push(0x7d);
    lget(c, t0);
    c.push(0x7d);
    lset(c, hi);
    lget(c, hi);
    lget(c, lo);
    c.extend_from_slice(&[0x84, 0x50, 0x04, 0x40]); // exact zero -> +0.0
    f64c(c, 0.0);
    c.extend_from_slice(&[0x0f, 0x0b]);
    lget(c, hi);
    c.extend_from_slice(&[0x50, 0x04, 0x40]); // hi == 0
    lget(c, lo);
    lset(c, hi);
    i64c(c, 0);
    lset(c, lo);
    lget(c, ep);
    i64c(c, 64);
    c.push(0x7d);
    lset(c, ep);
    lget(c, hi);
    i64c(c, 0);
    c.extend_from_slice(&[0x53, 0x04, 0x40]); // bit 63 of old lo was set
    lget(c, hi);
    i64c(c, 63);
    c.push(0x86);
    lset(c, lo);
    lget(c, hi);
    i64c(c, 1);
    c.push(0x88);
    lset(c, hi);
    lget(c, ep);
    i64c(c, 1);
    c.push(0x7c);
    lset(c, ep);
    c.extend_from_slice(&[0x0b, 0x0b]);
    lget(c, hi);
    c.push(0x79);
    i64c(c, 1);
    c.push(0x7d);
    ltee(c, t0);
    i64c(c, 0);
    c.extend_from_slice(&[0x55, 0x04, 0x40]); // lz > 0
    lget(c, hi);
    lget(c, t0);
    c.push(0x86);
    lget(c, lo);
    i64c(c, 64);
    lget(c, t0);
    c.extend_from_slice(&[0x7d, 0x88, 0x84]);
    lset(c, hi);
    lget(c, lo);
    lget(c, t0);
    c.push(0x86);
    lset(c, lo);
    lget(c, ep);
    lget(c, t0);
    c.push(0x7d);
    lset(c, ep);
    c.extend_from_slice(&[0x0b, 0x0b]);
}

/// Round normalized `(sp, ep, hi, lo)` to IEEE-754 `f64` (round-to-nearest-even).
fn emit_fma_f64_round(c: &mut Vec<u8>, r: [u32; 8]) {
    let [sp, ep, hi, lo, t0, t1, t2, t3] = r;
    let round_bit = |c: &mut Vec<u8>| {
        // t3 = (t2 >u 2^63) || (t2 == 2^63 && (lo != 0 || (t1 & 1) != 0))
        lget(c, t2);
        i64c(c, i64::MIN);
        c.push(0x56); // gt_u
        lget(c, t2);
        i64c(c, i64::MIN);
        c.push(0x51);
        lget(c, lo);
        i64c(c, 0);
        c.push(0x52);
        lget(c, t1);
        i64c(c, 1);
        c.push(0x83);
        i64c(c, 0);
        c.extend_from_slice(&[0x52, 0x72, 0x71, 0x72, 0xad]);
        lset(c, t3);
    };
    lget(c, ep);
    i64c(c, 0);
    c.extend_from_slice(&[0x57, 0x04, F64]); // if ep <= 0 (subnormal / underflow)
    i64c(c, 11);
    lget(c, ep);
    c.push(0x7d);
    ltee(c, t0);
    i64c(c, 64);
    c.extend_from_slice(&[0x59, 0x04, 0x40]); // sh >= 64 -> ±0.0
    lget(c, sp);
    c.extend_from_slice(&[0xbf, 0x0f, 0x0b]);
    lget(c, hi);
    lget(c, t0);
    c.push(0x88);
    lset(c, t1);
    lget(c, hi);
    i64c(c, 64);
    lget(c, t0);
    c.extend_from_slice(&[0x7d, 0x86]);
    lset(c, t2);
    round_bit(c);
    lget(c, sp);
    lget(c, t1);
    lget(c, t3);
    c.extend_from_slice(&[0x7c, 0x84, 0xbf, 0x05]); // else normal
    lget(c, hi);
    i64c(c, 10);
    c.push(0x88);
    lset(c, t1);
    lget(c, hi);
    i64c(c, 54);
    c.push(0x86);
    lset(c, t2);
    round_bit(c);
    lget(c, t1);
    lget(c, t3);
    c.push(0x7c);
    ltee(c, t1);
    i64c(c, 1_i64 << 53);
    c.extend_from_slice(&[0x51, 0x04, 0x40]);
    lget(c, t1);
    i64c(c, 1);
    c.push(0x88);
    lset(c, t1);
    lget(c, ep);
    i64c(c, 1);
    c.push(0x7c);
    lset(c, ep);
    c.push(0x0b);
    lget(c, ep);
    i64c(c, 0x7ff);
    c.extend_from_slice(&[0x59, 0x04, 0x40]); // overflow -> ±inf
    lget(c, sp);
    i64c(c, 0x7ff_i64 << 52);
    c.extend_from_slice(&[0x84, 0xbf, 0x0f, 0x0b]);
    lget(c, sp);
    lget(c, ep);
    i64c(c, 52);
    c.extend_from_slice(&[0x86, 0x84]);
    lget(c, t1);
    i64c(c, 0x000f_ffff_ffff_ffff);
    c.extend_from_slice(&[0x83, 0x84, 0xbf, 0x0b]);
}
