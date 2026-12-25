//! Steps that the helpers for math in `rand_ops.rs` and `trig_ops.rs` share.
//! Each writes instructions at the end of `c`.

use super::{f64c, lget, lset, uleb, F64};

/// Returns `value` when the `i32` on the stack is not 0.
pub(super) fn return_if(c: &mut Vec<u8>, value: f64) {
    c.extend_from_slice(&[0x04, 0x40]); // if
    f64c(c, value);
    c.extend_from_slice(&[0x0f, 0x0b]); // return, end
}

/// `from - v` when the `i32` on the stack is not 0, else `v`.
pub(super) fn minus_if(c: &mut Vec<u8>, from: f64, v: u32) {
    c.extend_from_slice(&[0x04, F64]); // if
    f64c(c, from);
    lget(c, v);
    c.push(0xa1); // f64.sub
    c.push(0x05); // else
    lget(c, v);
    c.push(0x0b); // end
}

/// `v < 0.0`, as an `i32`.
pub(super) fn below_zero(c: &mut Vec<u8>, v: u32) {
    lget(c, v);
    f64c(c, 0.0);
    c.push(0x63); // f64.lt
}

/// The polynomial of local `x`, by Horner's rule, into local `p`. The first
/// coefficient is that of the highest power.
pub(super) fn horner(c: &mut Vec<u8>, p: u32, x: u32, first: f64, others: &[f64]) {
    f64c(c, first);
    lset(c, p);
    for coeff in others {
        lget(c, p);
        lget(c, x);
        c.push(0xa2); // f64.mul
        f64c(c, *coeff);
        c.push(0xa0); // f64.add
        lset(c, p);
    }
}

/// `x - k * high - k * low`: a number that is not an `f64` is `high + low`.
pub(super) fn reduced(c: &mut Vec<u8>, x: u32, k: u32, high: f64, low: f64) {
    lget(c, x);
    for part in [high, low] {
        lget(c, k);
        f64c(c, part);
        c.push(0xa2); // f64.mul
        c.push(0xa1); // f64.sub
    }
}

/// The body of a function: how many locals it has of which type, then its
/// code.
pub(super) fn body(locals: &[(u64, u8)], code: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    uleb(&mut out, locals.len() as u64);
    for (count, ty) in locals {
        uleb(&mut out, *count);
        out.push(*ty);
    }
    out.extend_from_slice(code);
    out
}
