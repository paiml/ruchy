//! The built-ins by the aprender crates themselves: the code with which the
//! interpreter ran them until 5.21.0. It is the measure for the kernels.

use super::super::{bad, choice, err, float, floats, size, variant, Answer, Number, OK};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;

mod fft;
mod rand;
mod solve;
mod sparse;
mod tensor;

pub(super) use solve::call;

/// `Ok` of a vector of floats.
fn ok_floats<T: Number>(xs: &[T]) -> Answer {
    let out = xs.iter().map(|x| x.value()).collect();
    Ok(variant(OK, vec![Value::agg(out)]))
}

/// Faults unless `len` more floats can be reserved now. aprender
/// allocates its results itself, and a failure there would end the
/// process.
fn room(len: usize) -> Result<(), Fault> {
    let mut probe: Vec<f32> = Vec::new();
    probe.try_reserve_exact(len).map_err(|_| Fault::Memory)
}
