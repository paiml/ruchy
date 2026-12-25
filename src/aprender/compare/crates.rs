//! The built-ins by the aprender crates themselves, as the interpreter ran
//! them until 5.21.0: what the crate gives, and before it the refusals of
//! the built-in that the crate does not have or words another way. It is the
//! measure for the kernels, so nothing here comes from them.

use super::super::{err, float, floats, holding, size, Answer, Held, Number, OK};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;

mod fft;
mod rand;
mod solve;
mod sparse;
mod tensor;

pub(super) use solve::call;

/// The arguments of a call, which are of the types the built-in takes.
struct Args<'a>(&'a [Value]);

impl Args<'_> {
    fn nat(&self, k: usize) -> u64 {
        size(&self.0[k]).expect("a Nat")
    }

    /// A number the host can count to, as the crates count.
    fn count(&self, k: usize) -> usize {
        usize::try_from(self.nat(k)).expect("a count")
    }

    fn list<T: Number>(&self, k: usize) -> Vec<T> {
        floats(&self.0[k]).expect("a vector")
    }

    fn f32s(&self, k: usize) -> Vec<f32> {
        self.list(k)
    }

    fn number(&self, k: usize) -> f32 {
        float(&self.0[k]).expect("an f32")
    }

    fn flag(&self, k: usize) -> bool {
        matches!(self.0[k], Value::Bool(true))
    }
}

/// `Err` of an error with no field.
fn no(which: u32) -> Answer {
    Ok(err(which, Vec::new()))
}

/// `Err` of an error with a number.
fn at(which: u32, number: usize) -> Answer {
    Ok(err(which, vec![Value::Nat(number as u64)]))
}

fn ok(x: &impl Held) -> Answer {
    Ok(holding(OK, x.held()?))
}

/// Whether the product of `sizes` is `len`.
fn come_to(sizes: &[u64], len: usize) -> bool {
    let all = (sizes.iter()).try_fold(1_u128, |all, n| all.checked_mul(u128::from(*n)));
    sizes.contains(&0) && len == 0 || all == Some(len as u128)
}
