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
fn det_fma_f64(a: f64, b: f64, c: f64) -> f64 { a.mul_add(b, c) }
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
