//! The built-ins that are functions of floats, from floats to a float.

use crate::code::Prim;
use crate::det_math::{
    abs_f32, acos_f64, asin_f64, atan2_f64, atan_f64, cbrt_f64, ceil_f32, clamp_f32, clamp_f64,
    copysign_f32, copysign_f64, cosh_f64, erf_f64, exp2_f64, expm1_f64, floor_f32, fma_f32,
    fma_f64, gelu_f64, hypot_f32, hypot_f64, lerp_f32, lerp_f64, ln1p_f64, log10_f64, log2_f64,
    max_f32, max_f64, min_f32, min_f64, nearest_f32, pow_f64, relu_f32, relu_f64, sigmoid_f64,
    sign_f64, silu_f64, sinh_f64, smoothstep_f32, smoothstep_f64, softplus_f64, tan_f64, trunc_f32,
};
use crate::value::Value;

/// A function by how many floats it takes: of `f64`, or `32` of `f32`.
#[derive(Clone, Copy)]
enum Float {
    One(fn(f64) -> f64),
    Two(fn(f64, f64) -> f64),
    Three(fn(f64, f64, f64) -> f64),
    One32(fn(f32) -> f32),
    Two32(fn(f32, f32) -> f32),
    Three32(fn(f32, f32, f32) -> f32),
}

fn float(prim: Prim) -> Option<Float> {
    use Float::{One, One32, Three, Three32, Two, Two32};
    Some(match prim {
        Prim::Atan2F64 => Two(atan2_f64),
        Prim::AtanF64 => One(atan_f64),
        Prim::AsinF64 => One(asin_f64),
        Prim::AcosF64 => One(acos_f64),
        Prim::SinhF64 => One(sinh_f64),
        Prim::CoshF64 => One(cosh_f64),
        Prim::Log2F64 => One(log2_f64),
        Prim::Log10F64 => One(log10_f64),
        Prim::TanF64 => One(tan_f64),
        Prim::HypotF64 => Two(hypot_f64),
        Prim::Expm1F64 => One(expm1_f64),
        Prim::Ln1pF64 => One(ln1p_f64),
        Prim::SigmoidF64 => One(sigmoid_f64),
        Prim::SoftplusF64 => One(softplus_f64),
        Prim::ClampF64 => Three(clamp_f64),
        Prim::LerpF64 => Three(lerp_f64),
        Prim::SmoothstepF64 => Three(smoothstep_f64),
        Prim::AbsF32 => One32(abs_f32),
        Prim::CeilF32 => One32(ceil_f32),
        Prim::FloorF32 => One32(floor_f32),
        Prim::TruncF32 => One32(trunc_f32),
        Prim::NearestF32 => One32(nearest_f32),
        Prim::MinF32 => Two32(min_f32),
        Prim::MaxF32 => Two32(max_f32),
        Prim::CopysignF32 => Two32(copysign_f32),
        Prim::ClampF32 => Three32(clamp_f32),
        Prim::LerpF32 => Three32(lerp_f32),
        Prim::FmaF32 => Three32(fma_f32),
        Prim::FmaF64 => Three(fma_f64),
        Prim::SmoothstepF32 => Three32(smoothstep_f32),
        Prim::HypotF32 => Two32(hypot_f32),
        Prim::Exp2F64 => One(exp2_f64),
        Prim::CbrtF64 => One(cbrt_f64),
        Prim::ErfF64 => One(erf_f64),
        Prim::GeluF64 => One(gelu_f64),
        Prim::SiluF64 => One(silu_f64),
        Prim::SignF64 => One(sign_f64),
        Prim::ReluF64 => One(relu_f64),
        Prim::ReluF32 => One32(relu_f32),
        Prim::PowF64 => Two(pow_f64),
        Prim::MinF64 => Two(min_f64),
        Prim::MaxF64 => Two(max_f64),
        Prim::CopysignF64 => Two(copysign_f64),
        _ => return None,
    })
}

/// The value of `prim` for `args`. `None` when it is not one of these, or
/// its arguments are not what it takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Value> {
    use crate::det_math::{canon_f32, canon_f64};
    use Value::{F32, F64};
    Some(match (float(prim)?, args) {
        (Float::One(f), [F64(a)]) => F64(canon_f64(f(*a))),
        (Float::Two(f), [F64(a), F64(b)]) => F64(canon_f64(f(*a, *b))),
        (Float::Three(f), [F64(a), F64(b), F64(c)]) => F64(canon_f64(f(*a, *b, *c))),
        (Float::One32(f), [F32(a)]) => F32(canon_f32(f(*a))),
        (Float::Two32(f), [F32(a), F32(b)]) => F32(canon_f32(f(*a, *b))),
        (Float::Three32(f), [F32(a), F32(b), F32(c)]) => F32(canon_f32(f(*a, *b, *c))),
        _ => return None,
    })
}

/// Whether `prim` is one of these.
pub(crate) fn has(prim: Prim) -> bool {
    float(prim).is_some()
}
