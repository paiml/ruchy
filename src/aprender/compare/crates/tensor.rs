//! The tensors by aprender-tensor.

use super::*;
use trueno_tensor::{
    batch_matmul, einsum, einsum_shape, matmul, outer, trace, Tensor, TensorError,
};

/// The variants of the prelude's `TensorError`, by index.
const DATA_LENGTH: u32 = 0;
const SHAPE: u32 = 1;
const SUBSCRIPT: u32 = 2;
const DIMENSION: u32 = 3;

/// What `then` makes of what the crate gave.
fn by<T>(given: Result<T, TensorError>, then: impl FnOnce(T) -> Answer) -> Answer {
    match given {
        Ok(x) => then(x),
        Err(TensorError::DataLengthMismatch { .. }) => no(DATA_LENGTH),
        Err(TensorError::ShapeMismatch { .. }) => no(SHAPE),
        Err(TensorError::InvalidSubscript(_)) => no(SUBSCRIPT),
        Err(TensorError::ContractionDimensionMismatch { .. }) => no(DIMENSION),
        Err(TensorError::TooLarge) => Err(Fault::Memory),
    }
}

/// The shape at `k`, if each number has 32 bits.
fn shape(given: &Args, k: usize) -> Option<Vec<usize>> {
    let list = given.list::<u64>(k);
    let narrow = |n: &u64| u32::try_from(*n).ok().map(|n| n as usize);
    list.iter().map(narrow).collect()
}

/// Runs `then` on the tensor of the two arguments from `k` on.
fn with(given: &Args, k: usize, then: impl FnOnce(Tensor) -> Answer) -> Answer {
    match shape(given, k) {
        Some(dims) => by(Tensor::new(dims, given.f32s(k + 1)), then),
        None => no(DATA_LENGTH),
    }
}

/// What `run` makes of the two tensors from `k` on, a sum that `text` names.
fn product(
    text: &str,
    given: &Args,
    k: usize,
    run: impl FnOnce(&Tensor, &Tensor) -> Result<Tensor, TensorError>,
) -> Answer {
    with(given, k, |a| {
        with(given, k + 2, |b| {
            let sizes = einsum_shape(text, a.shape(), b.shape());
            by(sizes, |sizes| {
                // aprender would end the process if there is no room.
                let len = (sizes.iter()).fold(1_usize, |all, n| all.saturating_mul(*n));
                let len = if sizes.contains(&0) { 0 } else { len };
                if Vec::<f32>::new().try_reserve_exact(len).is_err() {
                    return Err(Fault::Memory);
                }
                by(run(&a, &b), |c| {
                    let dims: Vec<u64> = c.shape().iter().map(|n| *n as u64).collect();
                    ok(&(dims, c.data().to_vec()))
                })
            })
        })
    })
}

/// Runs the built-in `prim` if it is one of the tensor functions.
pub(super) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    let given = &Args(args);
    let numbers = |t: Tensor| ok(&t.data().to_vec());
    Some(match prim {
        Prim::Tensor => with(given, 0, numbers),
        Prim::Reshape => with(given, 0, |t| match shape(given, 2) {
            Some(dims) => by(t.reshape(dims), numbers),
            None => no(SHAPE),
        }),
        Prim::Trace => with(given, 0, |t| by(trace(&t), |sum| ok(&sum))),
        Prim::Einsum => match &args[0] {
            Value::Str(text) => product(text, given, 1, |a, b| einsum(text, a, b)),
            _ => panic!("no subscripts"),
        },
        Prim::Matmul => product("ij,jk->ik", given, 0, matmul),
        Prim::BatchMatmul => product("bij,bjk->bik", given, 0, batch_matmul),
        Prim::Outer => product("i,j->ij", given, 0, outer),
        _ => return sparse::call(prim, args),
    })
}

#[test]
fn a_result_too_large_to_count_is_a_memory_fault() {
    let given: Result<(), _> = Err(TensorError::TooLarge);
    assert_eq!(by(given, |()| no(0)).err(), Some(Fault::Memory));
}
