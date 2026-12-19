//! The tensor built-ins of the prelude, over aprender's tensor and its
//! two-input Einstein summation.
//!
//! A tensor is a shape, `Vec Nat ?`, and its numbers in row-major
//! order, `Vec f32 ?`. A result that is a tensor is the pair of the
//! two. The summation multiplies and adds f32 in a stated order and
//! calls no function of the host math library, so a result has the
//! same bits on every host.
//!
//! So that a 32-bit host and a 64-bit host agree, a dimension of 2^32
//! or more is refused on every host (with `DataLength`, or with `Shape`
//! when it is in the new shape of `reshape`), and a result
//! with more numbers than the host can count is a memory fault, as is
//! one the host cannot reserve.

use crate::aprender::{bad, err, floats, room, size, variant, Float, OK};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;
use trueno_tensor::{einsum_shape, Tensor, TensorError};

/// The variants of `TensorError`, by index.
const DATA_LENGTH: u32 = 0;
const SHAPE: u32 = 1;
const SUBSCRIPT: u32 = 2;
const DIMENSION: u32 = 3;

type Answer = Result<Value, Fault>;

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
        _ => return crate::sparse::call(prim, args),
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

#[cfg(test)]
mod tests {
    use super::*;

    const ERR: u32 = 1;

    /// xorshift64*: the inputs are the same on every run.
    struct Gen(u64);

    impl Gen {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }

        /// A float: mostly small, sometimes a value that is hard.
        fn float(&mut self) -> f32 {
            match self.below(16) {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::NEG_INFINITY,
                3 => f32::MAX,
                4 => f32::from_bits(self.next() as u32),
                _ => (self.below(2001) as f32 - 1000.0) / 8.0,
            }
        }

        fn floats(&mut self, len: usize) -> Value {
            Value::agg((0..len).map(|_| Value::F32(self.float())).collect())
        }

        /// A dimension: mostly small, now and then one far too large.
        fn dim(&mut self) -> u64 {
            match self.below(64) {
                0 => u64::MAX,
                1 => 1 << 32,
                2 => u64::from(u32::MAX),
                _ => self.below(4),
            }
        }
    }

    fn nats(xs: &[u64]) -> Value {
        Value::agg(xs.iter().map(|&n| Value::Nat(n)).collect())
    }

    fn vector(xs: &[f32]) -> Value {
        Value::agg(xs.iter().map(|&x| Value::F32(x)).collect())
    }

    fn text(s: &str) -> Value {
        Value::Str(std::rc::Rc::from(s))
    }

    /// A result as the tests read it: the shape (empty for a built-in
    /// that gives none) and the numbers, or the index of the error.
    type Outcome = Result<(Vec<u64>, Vec<f32>), u32>;

    fn list<T>(v: &Value, of: impl Fn(&Value) -> T) -> Vec<T> {
        let Value::Agg(items) = v else {
            panic!("not a vector");
        };
        items.as_slice().iter().map(of).collect()
    }

    fn outcome(v: &Value) -> Outcome {
        let Value::Variant(which, fields) = v else {
            panic!("not a Result");
        };
        let inner = &fields.0[0];
        if *which == ERR {
            let Value::Variant(index, _) = inner else {
                panic!("not a TensorError");
            };
            return Err(*index);
        }
        let float = |v: &Value| f32::of(v).unwrap();
        Ok(match inner {
            Value::Agg(items) if matches!(items.first(), Some(Value::Agg(_))) => (
                list(&items.as_slice()[0], |n| size(n).unwrap()),
                list(&items.as_slice()[1], float),
            ),
            Value::Agg(_) => (Vec::new(), list(inner, float)),
            one => (Vec::new(), vec![float(one)]),
        })
    }

    fn run(prim: Prim, args: &[Value]) -> Outcome {
        outcome(&call(prim, args).unwrap().unwrap())
    }

    /// A shape and its numbers.
    type Operand<'a> = (&'a [u64], &'a [f32]);

    fn pair(a: Operand, b: Operand) -> Vec<Value> {
        vec![nats(a.0), vector(a.1), nats(b.0), vector(b.1)]
    }

    fn sum(subscripts: &str, a: Operand, b: Operand) -> Outcome {
        let mut args = vec![text(subscripts)];
        args.extend(pair(a, b));
        run(Prim::Einsum, &args)
    }

    const SIX: [f32; 6] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    const NEXT: [f32; 6] = [7.0, 8.0, 9.0, 10.0, 11.0, 12.0];

    #[test]
    fn only_the_tensor_functions_are_run_here() {
        assert!(call(Prim::Sum, &[vector(&[1.0])]).is_none());
        assert!(call(Prim::Threefry, &[]).is_none());
    }

    #[test]
    fn a_tensor_is_a_shape_that_fits_its_numbers() {
        let got = run(Prim::Tensor, &[nats(&[2, 3]), vector(&SIX)]);
        assert_eq!(got, Ok((vec![], SIX.to_vec())));
        assert_eq!(
            run(Prim::Tensor, &[nats(&[2, 2]), vector(&SIX)]),
            Err(DATA_LENGTH)
        );
        // No dimension: one number. A dimension of 0: none.
        assert!(run(Prim::Tensor, &[nats(&[]), vector(&[7.0])]).is_ok());
        assert!(run(Prim::Tensor, &[nats(&[3, 0, 2]), vector(&[])]).is_ok());
        assert_eq!(
            run(Prim::Tensor, &[nats(&[]), vector(&[])]),
            Err(DATA_LENGTH)
        );
    }

    #[test]
    fn a_dimension_of_two_to_the_32_is_refused_on_every_host() {
        let most = u64::from(u32::MAX);
        assert!(run(Prim::Tensor, &[nats(&[most, 0]), vector(&[])]).is_ok());
        assert_eq!(
            run(Prim::Tensor, &[nats(&[most + 1, 0]), vector(&[])]),
            Err(DATA_LENGTH)
        );
        assert_eq!(
            run(Prim::Tensor, &[nats(&[most, most, most]), vector(&[1.0])]),
            Err(DATA_LENGTH)
        );
        let args = [nats(&[0]), vector(&[]), nats(&[most + 1, 0])];
        assert_eq!(run(Prim::Reshape, &args), Err(SHAPE));
        let args = [nats(&[u64::MAX, 0]), vector(&[])];
        assert_eq!(run(Prim::Trace, &args), Err(DATA_LENGTH));
    }

    #[test]
    fn reshape_keeps_the_numbers() {
        let args = [nats(&[2, 3]), vector(&SIX), nats(&[3, 2])];
        assert_eq!(run(Prim::Reshape, &args), Ok((vec![], SIX.to_vec())));
        let args = [nats(&[2, 3]), vector(&SIX), nats(&[4, 2])];
        assert_eq!(run(Prim::Reshape, &args), Err(SHAPE));
        let args = [nats(&[2, 2]), vector(&SIX), nats(&[3, 2])];
        assert_eq!(run(Prim::Reshape, &args), Err(DATA_LENGTH));
    }

    #[test]
    fn matmul_outer_and_batch_matmul_are_exact() {
        let got = run(Prim::Matmul, &pair((&[2, 3], &SIX), (&[3, 2], &NEXT)));
        assert_eq!(got, Ok((vec![2, 2], vec![58.0, 64.0, 139.0, 154.0])));
        let got = run(
            Prim::Outer,
            &pair((&[2], &[1.0, 2.0]), (&[3], &[3.0, 4.0, 5.0])),
        );
        assert_eq!(got, Ok((vec![2, 3], vec![3.0, 4.0, 5.0, 6.0, 8.0, 10.0])));
        let x = [1.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.0, 4.0];
        let y = [1.0, 2.0, 3.0, 4.0, 1.0, 2.0, 3.0, 4.0];
        let got = run(Prim::BatchMatmul, &pair((&[2, 2, 2], &x), (&[2, 2, 2], &y)));
        let want = vec![1.0, 2.0, 3.0, 4.0, 7.0, 10.0, 15.0, 22.0];
        assert_eq!(got, Ok((vec![2, 2, 2], want)));
    }

    #[test]
    fn the_named_products_refuse_a_wrong_shape() {
        let wrong = pair((&[2, 3], &SIX), (&[2, 3], &SIX));
        assert_eq!(run(Prim::Matmul, &wrong), Err(DIMENSION));
        assert_eq!(run(Prim::Outer, &wrong), Err(SUBSCRIPT));
        assert_eq!(run(Prim::BatchMatmul, &wrong), Err(SUBSCRIPT));
        let short = pair((&[2, 2], &SIX), (&[3, 2], &NEXT));
        assert_eq!(run(Prim::Matmul, &short), Err(DATA_LENGTH));
        let short = pair((&[2, 3], &SIX), (&[3, 3], &NEXT));
        assert_eq!(run(Prim::Matmul, &short), Err(DATA_LENGTH));
    }

    #[test]
    fn einsum_sums_in_the_stated_order() {
        let ones = [1.0, 1.0, 1.0];
        let got = sum("ij,jk->ik", (&[1, 3], &[1e8, 1.0, -1e8]), (&[3, 1], &ones));
        assert_eq!(got, Ok((vec![1, 1], vec![0.0])));
        let got = sum("ij,jk->ik", (&[1, 3], &[1e8, -1e8, 1.0]), (&[3, 1], &ones));
        assert_eq!(got, Ok((vec![1, 1], vec![1.0])));
        // A result of no dimension is one number.
        let got = sum("i,i->", (&[3], &[1.0, 2.0, 3.0]), (&[3], &[4.0, 5.0, 6.0]));
        assert_eq!(got, Ok((vec![], vec![32.0])));
        // A size of 0 that is summed away leaves zeros.
        let got = sum("ij,jk->ik", (&[2, 0], &[]), (&[0, 2], &[]));
        assert_eq!(got, Ok((vec![2, 2], vec![0.0; 4])));
        let got = sum("ij,jk->ki", (&[2, 3], &SIX), (&[3, 2], &NEXT));
        assert_eq!(got, Ok((vec![2, 2], vec![58.0, 139.0, 64.0, 154.0])));
    }

    #[test]
    fn einsum_refuses_bad_subscripts_and_sizes() {
        let (a, b): (Operand, Operand) = ((&[2, 3], &SIX), (&[3, 2], &NEXT));
        for bad in [
            "",
            "ij,jk",
            "ij->ij",
            "ij,jk,kl->il",
            "iJ,jk->ik",
            "i,jk->ik",
            "ij,kl->il",
            "ij,jk->iz",
            "ij,jk->i\u{e9}",
        ] {
            assert_eq!(sum(bad, a, b), Err(SUBSCRIPT), "{bad}");
        }
        assert_eq!(sum("ij,jk->ik", a, a), Err(DIMENSION));
        assert_eq!(sum("ij,jk->ik", (&[2, 2], &SIX), b), Err(DATA_LENGTH));
    }

    #[test]
    fn a_result_too_large_to_hold_is_a_memory_fault() {
        let most = u64::from(u32::MAX);
        // most * most numbers: more than any host can reserve, and on a
        // 32-bit host more than it can count.
        let mut args = vec![text("ia,ja->ij")];
        args.extend(pair((&[most, 0], &[]), (&[most, 0], &[])));
        assert!(matches!(
            call(Prim::Einsum, &args),
            Some(Err(Fault::Memory))
        ));
        let wide = pair((&[most], &[]), (&[most], &[]));
        assert_eq!(run(Prim::Outer, &wide), Err(DATA_LENGTH));
        assert!(matches!(
            refused(&TensorError::TooLarge),
            Err(Fault::Memory)
        ));
    }

    #[test]
    fn trace_is_the_diagonal_sum() {
        let m = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(
            run(Prim::Trace, &[nats(&[2, 2]), vector(&m)]),
            Ok((vec![], vec![5.0]))
        );
        let big = [1e8, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1e8];
        assert_eq!(
            run(Prim::Trace, &[nats(&[3, 3]), vector(&big)]),
            Ok((vec![], vec![0.0]))
        );
        assert_eq!(
            run(Prim::Trace, &[nats(&[0, 0]), vector(&[])]),
            Ok((vec![], vec![0.0]))
        );
        assert_eq!(
            run(Prim::Trace, &[nats(&[2, 3]), vector(&SIX)]),
            Err(SUBSCRIPT)
        );
        assert_eq!(
            run(Prim::Trace, &[nats(&[6]), vector(&SIX)]),
            Err(SUBSCRIPT)
        );
        assert_eq!(
            run(Prim::Trace, &[nats(&[2, 2]), vector(&SIX)]),
            Err(DATA_LENGTH)
        );
    }

    #[test]
    fn a_nan_in_a_result_is_the_canonical_one() {
        let strange = f32::from_bits(0xFFC0_1234);
        let got = run(Prim::Tensor, &[nats(&[1]), vector(&[strange])]).unwrap();
        assert_eq!(got.1[0].to_bits(), f32::NAN.to_bits());
        let got = run(Prim::Trace, &[nats(&[1, 1]), vector(&[strange])]).unwrap();
        assert_eq!(got.1[0].to_bits(), f32::NAN.to_bits());
        let one = pair((&[1], &[strange]), (&[1], &[1.0]));
        let got = run(Prim::Outer, &one).unwrap();
        assert_eq!(got.1[0].to_bits(), f32::NAN.to_bits());
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_an_internal_fault() {
        let internal = |prim, args: &[Value]| {
            assert!(matches!(call(prim, args), Some(Err(Fault::Internal(_)))));
        };
        let (s, v) = (nats(&[1]), vector(&[1.0]));
        internal(Prim::Tensor, &[Value::Nat(1), v.clone()]);
        internal(Prim::Tensor, &[s.clone(), Value::Nat(1)]);
        internal(Prim::Tensor, &[v.clone(), v.clone()]);
        internal(Prim::Reshape, &[s.clone(), v.clone(), Value::Nat(1)]);
        internal(Prim::Reshape, &[Value::Nat(1), v.clone(), s.clone()]);
        internal(Prim::Trace, &[Value::Nat(1), v.clone()]);
        internal(
            Prim::Matmul,
            &[s.clone(), v.clone(), Value::Nat(1), v.clone()],
        );
        internal(
            Prim::Matmul,
            &[Value::Nat(1), v.clone(), s.clone(), v.clone()],
        );
        internal(Prim::Einsum, &[Value::Nat(1), s.clone(), v.clone(), s, v]);
    }

    /// A subscript: with `right` one of a few that fit the shapes the
    /// round draws, otherwise sometimes any text of the alphabet below.
    fn subscripts(gen: &mut Gen, right: bool) -> String {
        const GOOD: [&str; 8] = [
            "ij,jk->ik",
            "ij,jk->ki",
            "ij,ij->",
            "ij,ji->i",
            "ij,jk->ijk",
            "ij,ji->",
            "ii,ij->j",
            "ij,jj->ji",
        ];
        if right || gen.below(4) != 0 {
            return GOOD[gen.below(8) as usize].to_string();
        }
        const ALPHABET: [char; 8] = ['i', 'j', 'k', ',', '-', '>', 'Z', ' '];
        let len = gen.below(12);
        let mut out: String = (0..len).map(|_| ALPHABET[gen.below(8) as usize]).collect();
        if gen.below(2) == 0 {
            out.insert_str(gen.below(len + 1) as usize, "->");
        }
        out
    }

    /// A shape and numbers. With `right` the shape is `[n, n]` and the
    /// numbers fit it; otherwise any small shape, and numbers that fit
    /// it most of the time.
    fn operand(gen: &mut Gen, n: u64, right: bool) -> (Vec<u64>, Value) {
        if right {
            return (vec![n, n], gen.floats((n * n) as usize));
        }
        let dims: Vec<u64> = (0..gen.below(4)).map(|_| gen.dim()).collect();
        let fitting = dims.iter().fold(1_u64, |p, d| p.saturating_mul(*d));
        let len = if gen.below(4) != 0 && fitting <= 64 {
            fitting
        } else {
            gen.below(20)
        };
        (dims, gen.floats(len as usize))
    }

    /// The arguments of one round.
    fn round(gen: &mut Gen, prim: Prim, right: bool) -> Vec<Value> {
        let n = gen.below(4);
        let (dims, data) = operand(gen, n, right);
        let mut args = vec![nats(&dims), data];
        match prim {
            Prim::Tensor | Prim::Trace => {}
            Prim::Reshape => {
                let new = if right {
                    vec![n * n]
                } else {
                    operand(gen, n, false).0
                };
                args.push(nats(&new));
            }
            _ => {
                let (dims, data) = operand(gen, n, right);
                args.extend([nats(&dims), data]);
            }
        }
        if prim == Prim::Einsum {
            args.insert(0, text(&subscripts(gen, right)));
        }
        args
    }

    /// Whether the round asks for a result of more than 2^16 numbers.
    /// Such a result is right, and a host with the memory builds it; the
    /// audit does not, so that it runs on any host.
    fn large(prim: Prim, args: &[Value]) -> bool {
        let (subscripts, rest) = match (prim, &args[0]) {
            (Prim::Einsum, Value::Str(s)) => (s.to_string(), &args[1..]),
            (Prim::Matmul, _) => ("ij,jk->ik".to_string(), args),
            (Prim::BatchMatmul, _) => ("bij,bjk->bik".to_string(), args),
            (Prim::Outer, _) => ("i,j->ij".to_string(), args),
            _ => return false,
        };
        let (Ok(Some(a)), Ok(Some(b))) = (shape(&rest[0]), shape(&rest[2])) else {
            return false;
        };
        einsum_shape(&subscripts, &a, &b).is_ok_and(|out| count(&out) > 1 << 16)
    }

    /// The audit of the tensor functions: 1,000,000 rounds of inputs of
    /// every kind the types allow, and none panics. In half the rounds
    /// both tensors are square matrices of one size and the subscripts
    /// fit them: there no built-in but the two that need another rank
    /// refuses, and a result has as many numbers as its shape states.
    #[test]
    fn one_million_inputs_and_no_tensor_function_panics() {
        const ALL: [Prim; 7] = [
            Prim::Tensor,
            Prim::Reshape,
            Prim::Einsum,
            Prim::Matmul,
            Prim::BatchMatmul,
            Prim::Outer,
            Prim::Trace,
        ];
        let mut gen = Gen(0xD1B5_4A32_D192_ED03);
        let (mut accepted, mut faults, mut skipped) = (0_u32, 0_u32, 0_u32);
        for i in 0..1_000_000_u64 {
            let prim = ALL[(i % 7) as usize];
            let right = gen.below(2) == 0;
            let args = round(&mut gen, prim, right);
            assert_eq!(args.len(), prim.arity());
            if large(prim, &args) {
                assert!(!right, "round {i}");
                skipped += 1;
                continue;
            }
            let got = match call(prim, &args).unwrap() {
                Ok(v) => outcome(&v),
                Err(Fault::Memory) => {
                    assert!(!right, "round {i}");
                    faults += 1;
                    continue;
                }
                Err(_) => panic!("round {i}: an internal fault"),
            };
            match got {
                Ok((dims, numbers)) => {
                    if !dims.is_empty() {
                        let count: u64 = dims.iter().product();
                        assert_eq!(numbers.len() as u64, count, "round {i}");
                    }
                    accepted += 1;
                }
                Err(which) => {
                    assert!(which <= DIMENSION, "round {i}");
                    let rank = matches!(prim, Prim::BatchMatmul | Prim::Outer);
                    assert!(!right || rank, "round {i}: refused with {which}");
                }
            }
        }
        assert!(accepted > 350_000, "{accepted}");
        assert!(faults < 1_000, "{faults}");
        assert!(skipped < 10_000, "{skipped}");
    }
}
