//! The tensors by aprender-tensor.

use super::*;
use trueno_tensor::{einsum_shape, Tensor, TensorError};

/// The variants of `TensorError`, by index.
const DATA_LENGTH: u32 = 0;
const SHAPE: u32 = 1;
const SUBSCRIPT: u32 = 2;
const DIMENSION: u32 = 3;

/// A value of the language, or the `Err` the built-in gives instead.
type Checked<T> = Result<Result<T, Value>, Fault>;

/// Runs the built-in `prim` if it is one of the tensor functions.
/// `args` has as many values as the built-in takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    Some(match prim {
        Prim::Tensor => new(&args[0], &args[1]),
        Prim::Reshape => reshape(&args[0], &args[1], &args[2]),
        Prim::Einsum => einsum(&args[0], &args[1..]),
        Prim::Matmul => contract("ij,jk->ik", args, trueno_tensor::matmul),
        Prim::BatchMatmul => contract("bij,bjk->bik", args, trueno_tensor::batch_matmul),
        Prim::Outer => contract("i,j->ij", args, trueno_tensor::outer),
        Prim::Trace => trace(&args[0], &args[1]),
        _ => return sparse::call(prim, args),
    })
}

/// What a built-in gives for an error of aprender.
fn refused(e: &TensorError) -> Answer {
    let index = match e {
        TensorError::DataLengthMismatch { .. } => DATA_LENGTH,
        TensorError::ShapeMismatch { .. } => SHAPE,
        TensorError::InvalidSubscript(_) => SUBSCRIPT,
        TensorError::ContractionDimensionMismatch { .. } => DIMENSION,
        TensorError::TooLarge => return Err(Fault::Memory),
    };
    Ok(err(index, Vec::new()))
}

/// A shape as the host counts, or `None` if a dimension is 2^32 or more.
fn shape(v: &Value) -> Result<Option<Vec<usize>>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad("a tensor built-in given a shape that is not a vector"));
    };
    let mut out = Vec::new();
    out.try_reserve_exact(items.len())
        .map_err(|_| Fault::Memory)?;
    for item in items.as_slice() {
        let Some(n) = u32::try_from(size(item)?)
            .ok()
            .and_then(|n| usize::try_from(n).ok())
        else {
            return Ok(None);
        };
        out.push(n);
    }
    Ok(Some(out))
}

/// The tensor of a shape and its numbers, as `Tensor::new` checks them.
fn tensor(dims: &Value, data: &Value) -> Checked<Tensor> {
    let data: Vec<f32> = floats(data)?;
    let Some(dims) = shape(dims)? else {
        return Ok(Err(err(DATA_LENGTH, Vec::new())));
    };
    match Tensor::new(dims, data) {
        Ok(t) => Ok(Ok(t)),
        Err(e) => refused(&e).map(Err),
    }
}

/// The numbers of a tensor as a vector of the language.
fn numbers(t: &Tensor) -> Answer {
    let mut out = Vec::new();
    out.try_reserve_exact(t.len()).map_err(|_| Fault::Memory)?;
    out.extend(t.data().iter().map(|x| x.value()));
    Ok(Value::agg(out))
}

/// `Ok (shape, numbers)` of a tensor.
fn ok_tensor(t: &Tensor) -> Answer {
    let mut dims = Vec::new();
    dims.try_reserve_exact(t.ndim())
        .map_err(|_| Fault::Memory)?;
    dims.extend(t.shape().iter().map(|&n| Value::Nat(n as u64)));
    let pair = Value::agg(vec![Value::agg(dims), numbers(t)?]);
    Ok(variant(OK, vec![pair]))
}

/// `tensor shape data`: the numbers, if the shape has as many elements
/// as there are numbers. A shape with a dimension of 0 has no element;
/// the empty shape has one. `DataLength` otherwise.
fn new(dims: &Value, data: &Value) -> Answer {
    match tensor(dims, data)? {
        Ok(t) => Ok(variant(OK, vec![numbers(&t)?])),
        Err(refusal) => Ok(refusal),
    }
}

/// `reshape shape data new_shape`: the numbers, unchanged, if both
/// shapes have as many elements as there are numbers. `DataLength` if
/// the first shape does not, then `Shape` if the new one does not.
fn reshape(dims: &Value, data: &Value, new_dims: &Value) -> Answer {
    let t = match tensor(dims, data)? {
        Ok(t) => t,
        Err(refusal) => return Ok(refusal),
    };
    let Some(new_dims) = shape(new_dims)? else {
        return Ok(err(SHAPE, Vec::new()));
    };
    match t.reshape(new_dims) {
        Ok(t) => Ok(variant(OK, vec![numbers(&t)?])),
        Err(e) => refused(&e),
    }
}

/// The number of elements of a shape whose product aprender has checked:
/// 0 if a dimension is 0.
fn count(shape: &[usize]) -> usize {
    if shape.contains(&0) {
        0
    } else {
        shape.iter().product()
    }
}

/// The two tensors of `shape data shape data`.
fn two(args: &[Value]) -> Checked<(Tensor, Tensor)> {
    let a = match tensor(&args[0], &args[1])? {
        Ok(a) => a,
        Err(refusal) => return Ok(Err(refusal)),
    };
    Ok(tensor(&args[2], &args[3])?.map(|b| (a, b)))
}

/// Runs a two-input summation that aprender names by `subscripts`,
/// after it is known that the result has a size the host can reserve.
fn contract(
    subscripts: &str,
    args: &[Value],
    run: impl Fn(&Tensor, &Tensor) -> Result<Tensor, TensorError>,
) -> Answer {
    let (a, b) = match two(args)? {
        Ok(both) => both,
        Err(refusal) => return Ok(refusal),
    };
    let out = match einsum_shape(subscripts, a.shape(), b.shape()) {
        Ok(out) => out,
        Err(e) => return refused(&e),
    };
    room(count(&out))?;
    match run(&a, &b) {
        Ok(t) => ok_tensor(&t),
        Err(e) => refused(&e),
    }
}

/// `einsum subscripts shape_a a shape_b b`: the Einstein summation of
/// two tensors. `subscripts` is `"x,y->z"` in lowercase letters: `x`
/// and `y` name the dimensions of `a` and `b`, `z` those of the result.
/// Element `z` of the result is the sum of `a[x] * b[y]` over the
/// letters that are not in `z`, the last of them changing fastest, each
/// product added in f32 to the sum so far.
///
/// `DataLength` if a shape does not fit its numbers; `Subscript` if the
/// text is not of that form, a tensor has not as many dimensions as its
/// letters, a summed letter is in one input only, or a letter of `z` is
/// in neither; `Dimension` if a letter has two sizes.
fn einsum(subscripts: &Value, args: &[Value]) -> Answer {
    let Value::Str(subscripts) = subscripts else {
        return Err(bad("einsum given subscripts that are not a Str"));
    };
    contract(subscripts, args, |a, b| {
        trueno_tensor::einsum(subscripts, a, b)
    })
}

/// `trace shape data`: the sum of the diagonal of a square matrix, from
/// its first entry on, in f32. `DataLength` if the shape does not fit
/// the numbers, `Subscript` if the shape is not `[n, n]`.
fn trace(dims: &Value, data: &Value) -> Answer {
    let t = match tensor(dims, data)? {
        Ok(t) => t,
        Err(refusal) => return Ok(refusal),
    };
    match trueno_tensor::trace(&t) {
        Ok(sum) => Ok(variant(OK, vec![sum.value()])),
        Err(e) => refused(&e),
    }
}

#[test]
fn a_result_too_large_to_count_is_a_memory_fault() {
    let given = refused(&TensorError::TooLarge);
    assert!(matches!(given, Err(Fault::Memory)));
}
