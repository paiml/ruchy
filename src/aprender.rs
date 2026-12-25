//! The aprender built-ins of the prelude, as the interpreter calls them.
//!
//! What they compute is in `rust/kernels/*.rs`: the algorithms of the
//! `aprender-*` crates, each with the operations of the crate in the crate's
//! order. `ruchy transpile` writes the same text into its programs, so the
//! interpreter and a generated program run one implementation, and no crate
//! is needed to build ruchy. `aprender/compare.rs` holds each kernel, and
//! each built-in here, against its crate, bit by bit.
//!
//! A kernel checks all it requires, so no input makes one panic: an input
//! that breaks the requirement gives the `Err` of the built-in. Here and in
//! `fft`, `rand`, `sparse` and `tensor` values are read into slices, and
//! results made into values. What each built-in covers and who audited it is
//! recorded in `prelude::APRENDER`.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use crate::agg::AggRc;
use crate::code::Prim;
use crate::value::Value;
use crate::vm;
use std::rc::Rc;

// They are below this module because the kernels are private to it: their
// text is that of a program, which has nothing public.
#[path = "fft.rs"]
mod fft;
#[path = "rand.rs"]
mod rand;
#[path = "sparse.rs"]
mod sparse;
#[path = "tensor.rs"]
mod tensor;

#[cfg(test)]
mod compare;

/// How a kernel can end without a result. A program has more of these; the
/// kernels name only these two.
#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
enum Fault {
    Memory,
    Internal(&'static str),
}

include!("rust/kernels/common.rs");
include!("rust/kernels/solve.rs");
include!("rust/kernels/fft.rs");
include!("rust/kernels/rand.rs");
include!("rust/kernels/sparse.rs");
include!("rust/kernels/tensor.rs");

/// The fault of the machine for that of a kernel.
fn stop(fault: Fault) -> vm::Fault {
    match fault {
        Fault::Memory => vm::Fault::Memory,
        Fault::Internal(what) => bad(what),
    }
}

/// The variants of `Result`, by index.
pub(crate) const OK: u32 = 0;
const ERR: u32 = 1;

type Answer = Result<Value, vm::Fault>;

/// Runs the built-in `prim` if it is one of aprender's. `args` has as
/// many values as the built-in takes.
///
/// Never inlined: the interpreter asks here last, and with the kernels in its own dispatch each
/// step of a program that has nothing to do with them would cost more.
#[inline(never)]
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    run(prim, args).transpose()
}

/// The dense solvers, in the order of `SolveError`: a pivot that is not
/// positive and one that is 0 come with their number.
fn run(prim: Prim, args: &[Value]) -> Result<Option<Value>, vm::Fault> {
    let a = Args::new(args);
    let given = match prim {
        Prim::Cholesky => {
            let factor = cholesky_f64(&a.v(0), a.n(1));
            return a.answer(factor, &[1]);
        }
        Prim::CholeskySolve => {
            let solved = cholesky_solve_f64(&a.v(0), &a.v(2), a.n(1));
            return a.answer(solved, &[]);
        }
        Prim::CholeskyF32 => cholesky_f32(&a.v(0), a.n(1)),
        Prim::CholeskySolveF32 => cholesky_solve_f32(&a.v(0), &a.v(2), a.n(1)),
        Prim::LuSolve => lu_solve_f32(&a.v(0), &a.v(2), a.n(1)),
        Prim::LuL => lu_l_f32(&a.v(0), a.n(1)),
        Prim::LuU => lu_u_f32(&a.v(0), a.n(1)),
        Prim::LuP => lu_p_f32(&a.v(0), a.n(1)),
        Prim::Syrk => syrk_f32(&a.v(0), a.n(1), a.n(2), a.x(3), a.x(4), &a.v(5)),
        Prim::Syr2k => syr2k_f32(&a.v(0), &a.v(1), a.n(2), a.n(3), a.x(4), a.x(5), &a.v(6)),
        Prim::Trmm => trmm_f32(&a.v(0), a.n(1), a.n(2), a.x(3), &a.v(4)),
        Prim::Symm => symm_f32(&a.v(0), &a.v(1), a.n(2), a.n(3), a.x(4), a.x(5), &a.v(6)),
        Prim::QrR => qr_r_f32(&a.v(0), a.n(1), a.n(2)),
        Prim::QrQ => qr_q_f32(&a.v(0), a.n(1), a.n(2)),
        Prim::QrSolve => qr_solve_f32(&a.v(0), a.n(1), a.n(2), &a.v(3)),
        Prim::Trsm => {
            // `Lower` and `Ones` are the first of their types.
            let (upper, ones) = (a.choice(3) != 0, a.choice(4) == 0);
            trsm_f32(&a.v(0), a.n(1), a.n(2), upper, ones, &a.v(5))
        }
        _ => return fft::run(prim, args),
    };
    a.answer(given, &[1, 3])
}

/// The `x` with `a * x = b`, for an `n` by `n` matrix `a` that is positive
/// definite, by its Cholesky factor.
pub(crate) fn solve_definite(a: &[f64], n: usize, b: &[f64]) -> Option<Vec<f64>> {
    let l = cholesky_f64(a, n as u64).ok()?.ok()?;
    cholesky_solve_f64(&l, b, n as u64).ok()?.ok()
}

pub(crate) fn bad(what: &str) -> vm::Fault {
    vm::Fault::Internal(what.to_string())
}

pub(crate) fn variant(index: u32, fields: Vec<Value>) -> Value {
    Value::Variant(index, AggRc::new(fields))
}

pub(crate) fn err(index: u32, fields: Vec<Value>) -> Value {
    variant(ERR, vec![variant(index, fields)])
}

/// A variant with one field, in one block and no vector.
fn holding(index: u32, field: Value) -> Value {
    Value::Variant(index, AggRc::of(&[field], Value::clone))
}

/// A number of the language that a vector can be read as and built from.
trait Number: Copy {
    fn of(v: &Value) -> Option<Self>;
    /// The value, with a NaN stored as the canonical one, as every float
    /// of the language is.
    fn value(self) -> Value;
}

impl Number for u64 {
    fn of(v: &Value) -> Option<u64> {
        match v {
            Value::Nat(n) => Some(*n),
            _ => None,
        }
    }

    fn value(self) -> Value {
        Value::Nat(self)
    }
}

impl Number for f64 {
    fn of(v: &Value) -> Option<f64> {
        match v {
            Value::F64(x) => Some(*x),
            _ => None,
        }
    }

    fn value(self) -> Value {
        Value::F64(if self.is_nan() { f64::NAN } else { self })
    }
}

impl Number for f32 {
    fn of(v: &Value) -> Option<f32> {
        match v {
            Value::F32(x) => Some(*x),
            _ => None,
        }
    }

    fn value(self) -> Value {
        Value::F32(if self.is_nan() { f32::NAN } else { self })
    }
}

/// What a kernel gives, as a value.
trait Held {
    fn held(&self) -> Answer;
}

impl Held for u64 {
    fn held(&self) -> Answer {
        Ok(self.value())
    }
}

impl Held for f32 {
    fn held(&self) -> Answer {
        Ok(self.value())
    }
}

impl<T: Number> Held for Vec<T> {
    fn held(&self) -> Answer {
        // The few words of a generator go straight into a block of values.
        if self.len() <= 4 {
            return Ok(Value::Agg(AggRc::of(self, |x| x.value())));
        }
        let mut out = room(self.len()).map_err(stop)?;
        out.extend(self.iter().map(|x| x.value()));
        Ok(Value::agg(out))
    }
}

impl<T: Held> Held for Rc<T> {
    fn held(&self) -> Answer {
        T::held(self)
    }
}

/// A tuple is the list of its fields.
macro_rules! tuple_held {
    ($($field:ident)+) => {
        impl<$($field: Held),+> Held for ($($field,)+) {
            #[allow(non_snake_case)]
            fn held(&self) -> Answer {
                let ($($field,)+) = self;
                Ok(Value::agg(vec![$($field.held()?),+]))
            }
        }
    };
}

tuple_held!(A B);
tuple_held!(A B C);
tuple_held!(A B C D E F);

/// The `Result` of a built-in: `Ok` of what its kernel gave, or `Err` of the
/// error with the number the kernel gave. The errors in `noted` have a field.
fn answer<T: Held>(given: Given<T>, noted: &[u32]) -> Answer {
    Ok(match given.map_err(stop)? {
        Ok(x) => holding(OK, x.held()?),
        Err((which, field)) if noted.contains(&which) => err(which, vec![field.value()]),
        Err((which, _)) => err(which, Vec::new()),
    })
}

/// A vector of numbers, copied out of its value. `none` is said of a value
/// that is no vector, `other` of one of other elements.
fn list<T: Number>(v: &Value, none: &str, other: &str) -> Result<Vec<T>, vm::Fault> {
    let Value::Agg(items) = v else {
        return Err(bad(none));
    };
    let mut out = room(items.len()).map_err(stop)?;
    for item in items.as_slice() {
        out.push(T::of(item).ok_or_else(|| bad(other))?);
    }
    Ok(out)
}

fn floats<T: Number>(v: &Value) -> Result<Vec<T>, vm::Fault> {
    list(
        v,
        "an aprender primitive given a value that is not a vector",
        "an aprender primitive given a vector of another element type",
    )
}

/// What is said of a size, or an element of a list of them, that is no `Nat`.
const NO_SIZE: &str = "an aprender primitive given a size that is not a Nat";

#[inline]
fn size(v: &Value) -> Result<u64, vm::Fault> {
    u64::of(v).ok_or_else(|| bad(NO_SIZE))
}

/// An `f32` argument that is one number.
fn float(v: &Value) -> Result<f32, vm::Fault> {
    f32::of(v).ok_or_else(|| bad("an aprender primitive given a scale that is not an f32"))
}

/// Which variant an argument of a type with no fields is.
fn choice(v: &Value) -> Result<u32, vm::Fault> {
    match v {
        Value::Variant(index, _) => Ok(*index),
        _ => Err(bad(
            "an aprender primitive given a choice that is not a variant",
        )),
    }
}

/// The arguments of a call. `ruchy check` gives each its type, so one of another type is a fault of the machine: the
/// first is kept, the kernel runs with nothing in its place, and `answer` gives the fault and not what the kernel said.
struct Args<'a> {
    args: &'a [Value],
    fault: std::cell::Cell<Option<vm::Fault>>,
}

impl<'a> Args<'a> {
    fn new(args: &'a [Value]) -> Args<'a> {
        let fault = std::cell::Cell::new(None);
        Args { args, fault }
    }

    fn or_nothing<T: Default>(&self, read: Result<T, vm::Fault>) -> T {
        read.unwrap_or_else(|fault| {
            self.fault.set(self.fault.take().or(Some(fault)));
            T::default()
        })
    }

    fn v<T: Number>(&self, k: usize) -> Vec<T> {
        self.or_nothing(floats(&self.args[k]))
    }

    /// A shape, offsets or columns.
    fn s(&self, k: usize) -> Vec<u64> {
        let none = "an aprender primitive given sizes that are not a vector";
        self.or_nothing(list(&self.args[k], none, NO_SIZE))
    }

    fn n(&self, k: usize) -> u64 {
        self.or_nothing(size(&self.args[k]))
    }

    fn x(&self, k: usize) -> f32 {
        self.or_nothing(float(&self.args[k]))
    }

    fn choice(&self, k: usize) -> u32 {
        self.or_nothing(choice(&self.args[k]))
    }

    fn flag(&self, k: usize) -> bool {
        self.or_nothing(fft::flag(&self.args[k]))
    }

    /// `answer` of what the kernel gave, if each argument had its type.
    fn answer<T: Held>(&self, given: Given<T>, noted: &[u32]) -> Result<Option<Value>, vm::Fault> {
        match self.fault.take() {
            Some(fault) => Err(fault),
            None => answer(given, noted).map(Some),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vm::Fault;

    /// The variants of `SolveError`, by index.
    const NOT_SQUARE: u32 = 0;
    const NOT_POSITIVE_DEFINITE: u32 = 1;
    const WRONG_LENGTH: u32 = 2;
    const SINGULAR: u32 = 3;
    const NOT_TALL: u32 = 4;

    fn built_in<const N: usize>(prim: Prim, args: [&Value; N]) -> Answer {
        call(prim, &args.map(Value::clone)).unwrap()
    }

    fn cholesky(a: &Value, n: &Value) -> Answer {
        built_in(Prim::Cholesky, [a, n])
    }

    fn cholesky_solve(l: &Value, n: &Value, b: &Value) -> Answer {
        built_in(Prim::CholeskySolve, [l, n, b])
    }

    fn cholesky_f32(a: &Value, n: &Value) -> Answer {
        built_in(Prim::CholeskyF32, [a, n])
    }

    fn cholesky_solve_f32(l: &Value, n: &Value, b: &Value) -> Answer {
        built_in(Prim::CholeskySolveF32, [l, n, b])
    }

    fn lu_solve(a: &Value, n: &Value, b: &Value) -> Answer {
        built_in(Prim::LuSolve, [a, n, b])
    }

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
        fn float(&mut self) -> f64 {
            match self.below(16) {
                0 => f64::NAN,
                1 => f64::INFINITY,
                2 => f64::NEG_INFINITY,
                3 => 0.0,
                4 => f64::MAX,
                5 => f64::MIN_POSITIVE,
                6 => f64::from_bits(self.next()),
                _ => (self.below(2001) as f64 - 1000.0) / 8.0,
            }
        }

        fn floats(&mut self, len: usize) -> Vec<f64> {
            (0..len).map(|_| self.float()).collect()
        }

        /// `m * transpose m + I` for a small whole-number `m`: positive
        /// definite, and exact in f64.
        fn positive_definite(&mut self, n: usize) -> Vec<f64> {
            let m: Vec<f64> = (0..n * n).map(|_| self.below(7) as f64 - 3.0).collect();
            let mut a = vec![0.0; n * n];
            for i in 0..n {
                for j in 0..n {
                    let dot: f64 = (0..n).map(|k| m[i * n + k] * m[j * n + k]).sum();
                    a[i * n + j] = dot + if i == j { 1.0 } else { 0.0 };
                }
            }
            a
        }
    }

    fn vector(xs: &[f64]) -> Value {
        Value::agg(xs.iter().map(|x| Value::F64(*x)).collect())
    }

    /// The floats of `Ok xs`, or `None` for an `Err`.
    fn ok(v: &Value) -> Option<Vec<f64>> {
        match v {
            Value::Variant(OK, fields) => Some(floats(&fields[0]).unwrap()),
            Value::Variant(ERR, _) => None,
            _ => panic!("not a Result"),
        }
    }

    /// The largest `|a - l * transpose l|` over the lower half.
    fn residual(a: &[f64], l: &[f64], n: usize) -> f64 {
        let mut worst: f64 = 0.0;
        for i in 0..n {
            for j in 0..=i {
                let dot: f64 = (0..n).map(|k| l[i * n + k] * l[j * n + k]).sum();
                worst = worst.max((a[i * n + j] - dot).abs());
            }
        }
        worst
    }

    /// The audit of `cholesky` and `cholesky_solve`: 1,000,000 inputs of
    /// every kind the types allow, and none panics. Half are matrices
    /// that meet what the factorization requires, and for those the
    /// result is checked too.
    #[test]
    fn a_million_inputs_and_no_panic() {
        let mut gen = Gen(0x9E37_79B9_7F4A_7C15);
        let (mut factored, mut refused) = (0u32, 0u32);
        for round in 0..1_000_000u32 {
            let n = gen.below(6) as usize;
            let good = round % 2 == 0;
            let (a, size) = if good {
                (gen.positive_definite(n), n as u64)
            } else {
                let len = if gen.below(4) == 0 {
                    gen.below(40) as usize
                } else {
                    n * n
                };
                let size = if gen.below(8) == 0 {
                    gen.next()
                } else {
                    n as u64
                };
                (gen.floats(len), size)
            };
            let b_len = if gen.below(8) == 0 {
                gen.below(8) as usize
            } else {
                n
            };
            let b = gen.floats(b_len);
            let got = cholesky(&vector(&a), &Value::Nat(size)).unwrap();
            match ok(&got) {
                Some(l) => {
                    factored += 1;
                    assert_eq!(l.len(), a.len());
                    if good {
                        assert!(residual(&a, &l, n) <= 1e-9, "{a:?}");
                    }
                    let x = cholesky_solve(&vector(&l), &Value::Nat(size), &vector(&b)).unwrap();
                    assert_eq!(ok(&x).map(|x| x.len()), (b.len() == n).then_some(n));
                }
                None => {
                    refused += 1;
                    assert!(!good, "{a:?}");
                }
            }
            // Any vector at all as the factor.
            let x = cholesky_solve(&vector(&a), &Value::Nat(size), &vector(&b)).unwrap();
            if let Some(x) = ok(&x) {
                assert_eq!(x.len(), b.len());
            }
        }
        assert!(
            factored >= 500_000 && refused >= 100_000,
            "{factored} {refused}"
        );
    }

    #[test]
    fn each_error_is_given_for_its_cause() {
        let show = |v: Value| match v {
            Value::Variant(ERR, f) => match &f[0] {
                Value::Variant(i, g) => (*i, g.len()),
                _ => panic!(),
            },
            _ => panic!("not an Err"),
        };
        let v = |xs: &[f64]| vector(xs);
        let n = |n: u64| Value::Nat(n);
        assert_eq!(
            show(cholesky(&v(&[1.0; 3]), &n(2)).unwrap()),
            (NOT_SQUARE, 0)
        );
        assert_eq!(
            show(cholesky(&v(&[1.0; 4]), &n(u64::MAX)).unwrap()),
            (NOT_SQUARE, 0)
        );
        assert_eq!(
            show(cholesky(&v(&[1.0; 4]), &n(1 << 32)).unwrap()),
            (NOT_SQUARE, 0)
        );
        assert_eq!(
            show(cholesky(&v(&[f64::NAN]), &n(1)).unwrap()),
            (NOT_POSITIVE_DEFINITE, 1)
        );
        assert_eq!(
            show(cholesky(&v(&[-1.0]), &n(1)).unwrap()),
            (NOT_POSITIVE_DEFINITE, 1)
        );
        assert_eq!(
            show(cholesky_solve(&v(&[1.0; 3]), &n(2), &v(&[1.0; 2])).unwrap()),
            (NOT_SQUARE, 0)
        );
        assert_eq!(
            show(cholesky_solve(&v(&[1.0; 4]), &n(2), &v(&[1.0])).unwrap()),
            (WRONG_LENGTH, 0)
        );
        // The empty matrix has the empty factor.
        assert_eq!(ok(&cholesky(&v(&[]), &n(0)).unwrap()), Some(Vec::new()));
        assert_eq!(
            ok(&cholesky_solve(&v(&[]), &n(0), &v(&[])).unwrap()),
            Some(Vec::new())
        );
    }

    #[test]
    fn a_nan_in_a_result_is_the_canonical_one() {
        let odd = f64::from_bits(0xFFF8_0000_0000_1234);
        let got = cholesky_solve(&vector(&[1.0]), &Value::Nat(1), &vector(&[odd])).unwrap();
        assert_eq!(ok(&got).unwrap()[0].to_bits(), f64::NAN.to_bits());
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_an_internal_fault() {
        let v = vector(&[1.0]);
        let internal = |r: Result<Value, Fault>| matches!(r, Err(Fault::Internal(_)));
        assert!(internal(cholesky(&Value::Nat(1), &Value::Nat(1))));
        assert!(internal(cholesky(&v, &Value::F64(1.0))));
        assert!(internal(cholesky(
            &Value::agg(vec![Value::Nat(1)]),
            &Value::Nat(1)
        )));
        assert!(internal(cholesky_solve(&v, &Value::Nat(1), &Value::Nat(1))));
    }

    impl Gen {
        fn float32(&mut self) -> f32 {
            match self.below(16) {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::NEG_INFINITY,
                3 => 0.0,
                4 => f32::MAX,
                5 => f32::MIN_POSITIVE,
                6 => f32::from_bits(self.next() as u32),
                _ => (self.below(2001) as f32 - 1000.0) / 8.0,
            }
        }

        fn floats32(&mut self, len: usize) -> Vec<f32> {
            (0..len).map(|_| self.float32()).collect()
        }
    }

    fn vector32(xs: &[f32]) -> Value {
        Value::agg(xs.iter().map(|x| Value::F32(*x)).collect())
    }

    fn ok32(v: &Value) -> Option<Vec<f32>> {
        match v {
            Value::Variant(OK, fields) => Some(floats(&fields[0]).unwrap()),
            Value::Variant(ERR, _) => None,
            _ => panic!("not a Result"),
        }
    }

    /// `x * y` for two `n` by `n` matrices in rows.
    fn product(x: &[f32], y: &[f32], n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..n {
                out[i * n + j] = (0..n).map(|k| x[i * n + k] * y[k * n + j]).sum();
            }
        }
        out
    }

    fn farthest(x: &[f32], y: &[f32]) -> f32 {
        x.iter()
            .zip(y)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max)
    }

    /// The audit of the f32 Cholesky and LU built-ins: 1,000,000 inputs
    /// of every kind the types allow, and none panics. Half are matrices
    /// that every factorization here accepts, and for those the results
    /// are checked too.
    #[test]
    fn a_million_f32_inputs_and_no_panic() {
        let mut gen = Gen(0xD1B5_4A32_D192_ED03);
        let (mut factored, mut refused) = (0u32, 0u32);
        for round in 0..1_000_000u32 {
            let n = gen.below(6) as usize;
            let good = round % 2 == 0;
            let (a, size) = if good {
                let a: Vec<f32> = gen.positive_definite(n).iter().map(|x| *x as f32).collect();
                (a, n as u64)
            } else {
                let len = if gen.below(4) == 0 {
                    gen.below(40) as usize
                } else {
                    n * n
                };
                let size = if gen.below(8) == 0 {
                    gen.next()
                } else {
                    n as u64
                };
                (gen.floats32(len), size)
            };
            let b_len = if gen.below(8) == 0 {
                gen.below(8) as usize
            } else {
                n
            };
            let b = gen.floats32(b_len);
            let (a_v, n_v, b_v) = (vector32(&a), Value::Nat(size), vector32(&b));
            let run = |prim: Prim, args: &[Value]| call(prim, args).unwrap().unwrap();
            let two = [a_v.clone(), n_v.clone()];
            let three = [a_v.clone(), n_v.clone(), b_v.clone()];
            match ok32(&run(Prim::CholeskyF32, &two)) {
                Some(l) => {
                    assert_eq!(l.len(), a.len());
                    let x = run(Prim::CholeskySolveF32, &[vector32(&l), n_v.clone(), b_v]);
                    assert_eq!(ok32(&x).map(|x| x.len()), (b.len() == n).then_some(n));
                }
                None => assert!(!good, "{a:?}"),
            }
            // Any vector at all as the factor.
            if let Some(x) = ok32(&run(Prim::CholeskySolveF32, &three)) {
                assert_eq!(x.len(), b.len());
            }
            let parts = [Prim::LuL, Prim::LuU, Prim::LuP].map(|p| ok32(&run(p, &two)));
            let solved = ok32(&run(Prim::LuSolve, &three));
            match parts {
                [Some(l), Some(u), Some(p)] => {
                    factored += 1;
                    assert_eq!([l.len(), u.len(), p.len()], [a.len(); 3]);
                    assert_eq!(solved.map(|x| x.len()), (b.len() == n).then_some(n));
                    if good {
                        let (pa, lu) = (product(&p, &a, n), product(&l, &u, n));
                        assert!(farthest(&pa, &lu) <= 1e-3, "{a:?}");
                    }
                }
                [None, None, None] => {
                    refused += 1;
                    assert!(!good && solved.is_none(), "{a:?}");
                }
                _ => panic!("the parts of one factorization disagree: {a:?}"),
            }
        }
        assert!(
            factored >= 500_000 && refused >= 100_000,
            "{factored} {refused}"
        );
    }

    #[test]
    fn each_f32_error_is_given_for_its_cause() {
        let show = |v: Value| match v {
            Value::Variant(ERR, f) => match &f[0] {
                Value::Variant(i, g) => (*i, floats_or_nat(g.as_slice())),
                _ => panic!(),
            },
            _ => panic!("not an Err"),
        };
        let v = |xs: &[f32]| vector32(xs);
        let n = |n: u64| Value::Nat(n);
        assert_eq!(
            show(cholesky_f32(&v(&[1.0; 3]), &n(2)).unwrap()),
            (NOT_SQUARE, None)
        );
        assert_eq!(
            show(cholesky_f32(&v(&[1.0, 2.0, 2.0, 1.0]), &n(2)).unwrap()),
            (NOT_POSITIVE_DEFINITE, Some(1))
        );
        assert_eq!(
            show(cholesky_solve_f32(&v(&[1.0; 3]), &n(2), &v(&[1.0; 2])).unwrap()),
            (NOT_SQUARE, None)
        );
        assert_eq!(
            show(cholesky_solve_f32(&v(&[1.0; 4]), &n(2), &v(&[1.0])).unwrap()),
            (WRONG_LENGTH, None)
        );
        assert_eq!(
            show(lu_solve(&v(&[1.0; 4]), &n(u64::MAX), &v(&[1.0; 2])).unwrap()),
            (NOT_SQUARE, None)
        );
        assert_eq!(
            show(lu_solve(&v(&[1.0, 2.0, 2.0, 4.0]), &n(2), &v(&[1.0; 2])).unwrap()),
            (SINGULAR, Some(1))
        );
        assert_eq!(
            show(lu_solve(&v(&[2.0, 5.0, 4.0, 6.0]), &n(2), &v(&[1.0])).unwrap()),
            (WRONG_LENGTH, None)
        );
        assert_eq!(
            show(built_in(Prim::LuP, [&v(&[0.0; 4]), &n(2)]).unwrap()),
            (SINGULAR, Some(0))
        );
        // The empty matrix has empty factors.
        let none = || v(&[]);
        assert_eq!(ok32(&cholesky_f32(&none(), &n(0)).unwrap()), Some(vec![]));
        assert_eq!(
            ok32(&lu_solve(&none(), &n(0), &none()).unwrap()),
            Some(vec![])
        );
    }

    /// The `Nat` an error carries, if it carries one.
    fn floats_or_nat(fields: &[Value]) -> Option<u64> {
        fields.first().map(|f| size(f).unwrap())
    }

    #[test]
    fn an_f32_nan_in_a_result_is_the_canonical_one() {
        let odd = f32::from_bits(0xFFC0_1234);
        let got = cholesky_solve_f32(&vector32(&[1.0]), &Value::Nat(1), &vector32(&[odd])).unwrap();
        assert_eq!(ok32(&got).unwrap()[0].to_bits(), f32::NAN.to_bits());
        // A NaN pivot is not refused.
        let l = cholesky_f32(&vector32(&[odd]), &Value::Nat(1)).unwrap();
        assert_eq!(ok32(&l).unwrap()[0].to_bits(), f32::NAN.to_bits());
    }

    #[test]
    fn an_f32_builtin_given_another_kind_is_an_internal_fault() {
        let (f64s, f32s) = (vector(&[1.0]), vector32(&[1.0]));
        let one = Value::Nat(1);
        let internal = |r: Result<Value, Fault>| matches!(r, Err(Fault::Internal(_)));
        assert!(internal(cholesky_f32(&f64s, &one)));
        assert!(internal(cholesky(&f32s, &one)));
        assert!(internal(cholesky_solve_f32(&f32s, &one, &f64s)));
        assert!(internal(lu_solve(&f32s, &one, &f64s)));
        assert!(internal(lu_solve(&f64s, &one, &f32s)));
        assert!(internal(built_in(Prim::LuL, [&f32s, &f32s])));
    }

    #[test]
    fn only_the_builtins_of_aprender_are_run_here() {
        assert!(call(Prim::Sum, &[vector(&[1.0])]).is_none());
        assert!(call(Prim::Map, &[]).is_none());
        let two = [vector32(&[2.0, 5.0, 4.0, 6.0]), Value::Nat(2)];
        let u = call(Prim::LuU, &two).unwrap().unwrap();
        assert_eq!(ok32(&u), Some(vec![4.0, 6.0, 0.0, 2.0]));
        let l = call(Prim::LuL, &two).unwrap().unwrap();
        assert_eq!(ok32(&l), Some(vec![1.0, 0.0, 0.5, 1.0]));
    }

    fn pick(index: u32) -> Value {
        variant(index, Vec::new())
    }

    /// What a `Result` of an f32 vector holds: the vector, or the index
    /// of the error and the `Nat` it carries.
    fn outcome(v: Value) -> Result<Vec<f32>, (u32, Option<u64>)> {
        match &v {
            Value::Variant(ERR, f) => match &f[0] {
                Value::Variant(i, g) => Err((*i, floats_or_nat(g.as_slice()))),
                _ => panic!("not an error"),
            },
            _ => Ok(ok32(&v).unwrap()),
        }
    }

    /// A memory fault is shown as an error with no index of its own.
    const NO_ROOM: u32 = u32::MAX;

    fn run(prim: Prim, args: &[Value]) -> Result<Vec<f32>, (u32, Option<u64>)> {
        match call(prim, args).unwrap() {
            Ok(v) => outcome(v),
            Err(Fault::Memory) => Err((NO_ROOM, None)),
            Err(_) => panic!("an internal fault"),
        }
    }

    /// The audit of the level-3, QR and triangular built-ins: 1,000,000
    /// rounds of inputs of every kind the types allow, and none panics.
    /// In half the rounds every length is right, and there each result
    /// is checked for its shape and for when it may be refused.
    #[test]
    fn a_million_level3_qr_and_trsm_inputs_and_no_panic() {
        let mut gen = Gen(0x9E37_79B9_7F4A_7C15);
        let mut refused = 0u32;
        for round in 0..1_000_000u32 {
            let good = round % 2 == 0;
            let (n, k) = (gen.below(5) as usize, gen.below(5) as usize);
            let len = |gen: &mut Gen, right: usize| {
                if good || gen.below(3) != 0 {
                    right
                } else {
                    gen.below(30) as usize
                }
            };
            let (nk, nn, rhs_len) = (len(&mut gen, n * k), len(&mut gen, n * n), len(&mut gen, n));
            let size = |gen: &mut Gen, right: usize| {
                Value::Nat(if good || gen.below(6) != 0 {
                    right as u64
                } else {
                    gen.next()
                })
            };
            let (n_v, k_v) = (size(&mut gen, n), size(&mut gen, k));
            let (a, b, c) = (gen.floats32(nk), gen.floats32(nk), gen.floats32(nn));
            let (alpha, beta) = (Value::F32(gen.float32()), Value::F32(gen.float32()));
            let (a_v, b_v, c_v) = (vector32(&a), vector32(&b), vector32(&c));
            let square = vector32(&gen.floats32(nn));
            let syrk = run(
                Prim::Syrk,
                &[
                    a_v.clone(),
                    n_v.clone(),
                    k_v.clone(),
                    alpha.clone(),
                    beta.clone(),
                    c_v.clone(),
                ],
            );
            let syr2k = run(
                Prim::Syr2k,
                &[
                    a_v.clone(),
                    b_v.clone(),
                    n_v.clone(),
                    k_v.clone(),
                    alpha.clone(),
                    beta.clone(),
                    c_v.clone(),
                ],
            );
            // `a` and `b` as `n` by `k` right-hand sides.
            let trmm = run(
                Prim::Trmm,
                &[
                    square.clone(),
                    n_v.clone(),
                    k_v.clone(),
                    alpha.clone(),
                    a_v.clone(),
                ],
            );
            let symm = run(
                Prim::Symm,
                &[
                    square.clone(),
                    a_v.clone(),
                    n_v.clone(),
                    k_v.clone(),
                    alpha,
                    beta,
                    b_v.clone(),
                ],
            );
            let (side, ones) = (pick(gen.below(2) as u32), gen.below(2) == 0);
            let trsm = run(
                Prim::Trsm,
                &[
                    square.clone(),
                    n_v.clone(),
                    k_v.clone(),
                    side,
                    pick(u32::from(!ones)),
                    a_v.clone(),
                ],
            );
            // `a` as an `n` by `k` matrix: tall when `n >= k`.
            let qr = [a_v.clone(), n_v.clone(), k_v.clone()];
            let (r, q) = (run(Prim::QrR, &qr), run(Prim::QrQ, &qr));
            let rhs = vector32(&gen.floats32(rhs_len));
            let solved = run(Prim::QrSolve, &[a_v, n_v, k_v, rhs]);
            if good {
                assert_eq!(syrk.map(|c| c.len()), Ok(n * n));
                assert_eq!(syr2k.map(|c| c.len()), Ok(n * n));
                assert_eq!(trmm.map(|b| b.len()), Ok(n * k));
                assert_eq!(symm.map(|c| c.len()), Ok(n * k));
                match trsm {
                    Ok(x) => assert_eq!(x.len(), n * k),
                    Err(e) => assert!(!ones && e.0 == SINGULAR, "{e:?}"),
                }
                if n < k {
                    assert_eq!(r, Err((NOT_TALL, None)));
                    assert_eq!(q, Err((NOT_TALL, None)));
                    assert_eq!(solved, Err((NOT_TALL, None)));
                } else {
                    assert_eq!(r.map(|r| r.len()), Ok(k * k));
                    assert_eq!(q.map(|q| q.len()), Ok(n * n));
                    match solved {
                        Ok(x) => assert_eq!(x.len(), k),
                        Err(e) => assert_eq!(e.0, SINGULAR),
                    }
                }
            } else {
                refused += u32::from(syrk.is_err()) + u32::from(solved.is_err());
            }
        }
        assert!(refused >= 100_000, "{refused}");
    }

    #[test]
    fn the_level3_qr_and_trsm_builtins_give_what_their_contract_states() {
        let v = |xs: &[f32]| vector32(xs);
        let n = |n: u64| Value::Nat(n);
        let f = Value::F32;
        let a = v(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(
            run(
                Prim::Syrk,
                &[a.clone(), n(2), n(2), f(2.0), f(3.0), v(&[1.0; 4])]
            ),
            Ok(vec![13.0, 25.0, 25.0, 53.0])
        );
        let identity = v(&[1.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            run(
                Prim::Syr2k,
                &[
                    a.clone(),
                    identity,
                    n(2),
                    n(2),
                    f(1.0),
                    f(0.0),
                    v(&[0.0; 4])
                ]
            ),
            Ok(vec![2.0, 5.0, 5.0, 8.0])
        );
        let lower = v(&[2.0, 9.0, 3.0, 4.0]);
        assert_eq!(
            run(Prim::Trmm, &[lower.clone(), n(2), n(2), f(2.0), a.clone()]),
            Ok(vec![4.0, 8.0, 30.0, 44.0])
        );
        assert_eq!(
            run(
                Prim::Symm,
                &[
                    v(&[1.0, 2.0, 2.0, 3.0]),
                    v(&[1.0, 2.0]),
                    n(2),
                    n(1),
                    f(2.0),
                    f(1.0),
                    v(&[1.0; 2])
                ]
            ),
            Ok(vec![11.0, 17.0])
        );
        let tall = [v(&[0.0, 2.0]), n(2), n(1)];
        assert_eq!(run(Prim::QrR, &tall), Ok(vec![-2.0]));
        assert_eq!(run(Prim::QrQ, &tall), Ok(vec![0.0, -1.0, -1.0, 0.0]));
        assert_eq!(
            run(Prim::QrSolve, &[v(&[0.0, 2.0]), n(2), n(1), v(&[0.0, 6.0])]),
            Ok(vec![3.0])
        );
        let (lower_side, upper_side, ones, stored) = (pick(0), pick(1), pick(0), pick(1));
        assert_eq!(
            run(
                Prim::Trsm,
                &[
                    lower,
                    n(2),
                    n(2),
                    lower_side.clone(),
                    stored.clone(),
                    v(&[2.0, 4.0, 15.0, 22.0])
                ]
            ),
            Ok(vec![1.0, 2.0, 3.0, 4.0])
        );
        assert_eq!(
            run(
                Prim::Trsm,
                &[
                    v(&[2.0, 3.0, 9.0, 4.0]),
                    n(2),
                    n(1),
                    upper_side,
                    stored.clone(),
                    v(&[8.0, 8.0])
                ]
            ),
            Ok(vec![1.0, 2.0])
        );
        assert_eq!(
            run(
                Prim::Trsm,
                &[
                    v(&[7.0, 9.0, 3.0, 0.0]),
                    n(2),
                    n(1),
                    lower_side.clone(),
                    ones,
                    v(&[1.0, 5.0])
                ]
            ),
            Ok(vec![1.0, 2.0])
        );
        // The first row met with a zero on the diagonal.
        assert_eq!(
            run(
                Prim::Trsm,
                &[
                    v(&[0.0; 4]),
                    n(2),
                    n(1),
                    lower_side.clone(),
                    stored.clone(),
                    v(&[1.0; 2])
                ]
            ),
            Err((SINGULAR, Some(0)))
        );
        // No rows, and more columns than should be counted through.
        let no_rows = |nrhs: u64| {
            let args = [
                v(&[]),
                n(0),
                n(nrhs),
                lower_side.clone(),
                stored.clone(),
                v(&[]),
            ];
            run(Prim::Trsm, &args)
        };
        assert_eq!(no_rows(u64::from(u32::MAX)), Ok(vec![]));
        // More than a 32-bit host can count: refused on every host.
        assert_eq!(no_rows(1 << 32), Err((WRONG_LENGTH, None)));
        assert_eq!(no_rows(u64::MAX), Err((WRONG_LENGTH, None)));
        let f = Value::F32;
        let syrk_of_none = |k: u64| {
            let args = [v(&[]), n(0), n(k), f(1.0), f(0.0), v(&[])];
            run(Prim::Syrk, &args)
        };
        assert_eq!(syrk_of_none(u64::from(u32::MAX)), Ok(vec![]));
        assert_eq!(syrk_of_none(1 << 32), Err((WRONG_LENGTH, None)));
    }

    #[test]
    fn each_level3_qr_and_trsm_error_is_given_for_its_cause() {
        let v = |xs: &[f32]| vector32(xs);
        let n = |n: u64| Value::Nat(n);
        let f = Value::F32;
        let wrong = Err((WRONG_LENGTH, None));
        let (four, three) = (v(&[1.0; 4]), v(&[1.0; 3]));
        for (a, c) in [(&three, &four), (&four, &three)] {
            assert_eq!(
                run(
                    Prim::Syrk,
                    &[a.clone(), n(2), n(2), f(1.0), f(1.0), c.clone()]
                ),
                wrong
            );
            assert_eq!(
                run(Prim::Trmm, &[a.clone(), n(2), n(2), f(1.0), c.clone()]),
                wrong
            );
            assert_eq!(
                run(
                    Prim::Trsm,
                    &[a.clone(), n(2), n(2), pick(0), pick(0), c.clone()]
                ),
                wrong
            );
        }
        for (a, b, c) in [
            (&three, &four, &four),
            (&four, &three, &four),
            (&four, &four, &three),
        ] {
            let seven = |prim| {
                run(
                    prim,
                    &[a.clone(), b.clone(), n(2), n(2), f(1.0), f(1.0), c.clone()],
                )
            };
            assert_eq!(seven(Prim::Syr2k), wrong);
            assert_eq!(seven(Prim::Symm), wrong);
        }
        // A size whose product with the other overflows is a wrong length.
        assert_eq!(
            run(
                Prim::Syrk,
                &[v(&[]), n(1 << 40), n(1 << 40), f(1.0), f(1.0), v(&[])]
            ),
            wrong
        );
        assert_eq!(
            run(Prim::QrR, &[four.clone(), n(1), n(4)]),
            Err((NOT_TALL, None))
        );
        assert_eq!(run(Prim::QrQ, &[three.clone(), n(2), n(2)]), wrong);
        assert_eq!(
            run(Prim::QrSolve, &[four.clone(), n(2), n(2), three.clone()]),
            wrong
        );
        assert_eq!(
            run(
                Prim::QrSolve,
                &[v(&[1.0, 0.0, 0.0, 0.0]), n(2), n(2), v(&[1.0; 2])]
            ),
            Err((SINGULAR, Some(1)))
        );
        // No column: `R` is empty, and `Q` is the identity.
        assert_eq!(run(Prim::QrR, &[v(&[]), n(2), n(0)]), Ok(vec![]));
        assert_eq!(
            run(Prim::QrQ, &[v(&[]), n(2), n(0)]),
            Ok(vec![1.0, 0.0, 0.0, 1.0])
        );
        // A `Q` too large to reserve is a memory fault, not an abort.
        let large = call(Prim::QrQ, &[v(&[]), n(u64::from(u32::MAX)), n(0)]).unwrap();
        assert!(matches!(large, Err(Fault::Memory)));
        // Rows that a 32-bit host cannot count are refused on every host.
        assert_eq!(
            run(Prim::QrQ, &[v(&[]), n(1 << 32), n(0)]),
            Err((WRONG_LENGTH, None))
        );
        let large = call(Prim::QrQ, &[v(&[]), n(1 << 31), n(0)]).unwrap();
        assert!(matches!(large, Err(Fault::Memory)));
    }

    #[test]
    fn a_level3_builtin_given_another_kind_is_an_internal_fault() {
        let internal = |prim: Prim, args: &[Value]| {
            matches!(call(prim, args).unwrap(), Err(Fault::Internal(_)))
        };
        let (v, one, f) = (vector32(&[1.0]), Value::Nat(1), Value::F32(1.0));
        assert!(internal(
            Prim::Syrk,
            &[
                v.clone(),
                one.clone(),
                one.clone(),
                one.clone(),
                f.clone(),
                v.clone()
            ]
        ));
        assert!(internal(
            Prim::Trmm,
            &[
                v.clone(),
                one.clone(),
                one.clone(),
                f.clone(),
                vector(&[1.0])
            ]
        ));
        assert!(internal(
            Prim::Trsm,
            &[v.clone(), one.clone(), one.clone(), f, pick(0), v.clone()]
        ));
        assert!(internal(Prim::QrR, &[v.clone(), v.clone(), one.clone()]));
        assert!(internal(
            Prim::QrSolve,
            &[v.clone(), one.clone(), one.clone(), one]
        ));
    }
}
