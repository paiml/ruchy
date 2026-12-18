//! The aprender primitives of the prelude, as the interpreter calls them.
//!
//! Each function here checks what the aprender function requires before
//! it calls it, so no input makes one panic: an input that breaks the
//! requirement gives the `Err` of the primitive. What each one covers and
//! who audited it is recorded in `prelude::APRENDER`.

use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;
use std::rc::Rc;
use trueno_solve::{
    cholesky as cholesky_of_f32, cholesky_f64, lu_factorize, CholeskyF64, CholeskyFactorization,
    LuFactorization, SolverError,
};

/// The variants of `Result`, and of `SolveError`, by index.
const OK: u32 = 0;
const ERR: u32 = 1;
const NOT_SQUARE: u32 = 0;
const NOT_POSITIVE_DEFINITE: u32 = 1;
const WRONG_LENGTH: u32 = 2;
const SINGULAR: u32 = 3;

/// Runs the built-in `prim` if it is one of aprender's. `args` has as
/// many values as the built-in takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Result<Value, Fault>> {
    Some(match prim {
        Prim::Cholesky => cholesky(&args[0], &args[1]),
        Prim::CholeskySolve => cholesky_solve(&args[0], &args[1], &args[2]),
        Prim::CholeskyF32 => cholesky_f32(&args[0], &args[1]),
        Prim::CholeskySolveF32 => cholesky_solve_f32(&args[0], &args[1], &args[2]),
        Prim::LuSolve => lu_solve(&args[0], &args[1], &args[2]),
        Prim::LuL => lu_part(&args[0], &args[1], LuFactorization::extract_l),
        Prim::LuU => lu_part(&args[0], &args[1], LuFactorization::extract_u),
        Prim::LuP => lu_part(&args[0], &args[1], LuFactorization::extract_p),
        _ => return None,
    })
}

fn bad(what: &str) -> Fault {
    Fault::Internal(what.to_string())
}

fn variant(index: u32, fields: Vec<Value>) -> Value {
    Value::Variant(index, Rc::new(crate::value::Items(fields)))
}

fn err(index: u32, fields: Vec<Value>) -> Value {
    variant(ERR, vec![variant(index, fields)])
}

/// A float of the language that a vector can be read as and built from.
trait Float: Copy {
    fn of(v: &Value) -> Option<Self>;
    /// The value, with a NaN stored as the canonical one, as every float
    /// of the language is.
    fn value(self) -> Value;
}

impl Float for f64 {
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

impl Float for f32 {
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

/// A vector of floats, copied out of its value.
fn floats<T: Float>(v: &Value) -> Result<Vec<T>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad(
            "an aprender primitive given a value that is not a vector",
        ));
    };
    let mut out = Vec::new();
    out.try_reserve_exact(items.0.len())
        .map_err(|_| Fault::Memory)?;
    for item in &items.0 {
        out.push(
            T::of(item).ok_or_else(|| {
                bad("an aprender primitive given a vector of another element type")
            })?,
        );
    }
    Ok(out)
}

fn size(v: &Value) -> Result<u64, Fault> {
    match v {
        Value::Nat(n) => Ok(*n),
        _ => Err(bad("an aprender primitive given a size that is not a Nat")),
    }
}

/// `Ok` of a vector of floats.
fn ok_floats<T: Float>(xs: &[T]) -> Result<Value, Fault> {
    let mut out = Vec::new();
    out.try_reserve_exact(xs.len()).map_err(|_| Fault::Memory)?;
    out.extend(xs.iter().map(|x| x.value()));
    Ok(variant(OK, vec![Value::agg(out)]))
}

/// Whether `len` is `n * n`, and `n` as the host counts.
fn square(len: usize, n: u64) -> Option<usize> {
    let n = usize::try_from(n).ok()?;
    (n.checked_mul(n)? == len).then_some(n)
}

/// `cholesky a n`: the lower factor `L` of the `n` by `n` matrix `a`, in
/// rows, with `a = L * transpose L`. Only the lower half of `a` is read.
pub(crate) fn cholesky(a: &Value, n: &Value) -> Result<Value, Fault> {
    let a: Vec<f64> = floats(a)?;
    let Some(n) = square(a.len(), size(n)?) else {
        return Ok(err(NOT_SQUARE, Vec::new()));
    };
    match cholesky_f64(&a, n) {
        Ok(factor) => ok_floats(&factor.l),
        Err(SolverError::NotPositiveDefinite(j)) => {
            Ok(err(NOT_POSITIVE_DEFINITE, vec![Value::Nat(j as u64)]))
        }
        Err(_) => Err(bad(
            "`cholesky` refused a matrix of the length it was checked to have",
        )),
    }
}

/// `cholesky_solve l n b`: the `x` with `l * transpose l * x = b`, for a
/// lower factor `l` that `cholesky` gave.
pub(crate) fn cholesky_solve(l: &Value, n: &Value, b: &Value) -> Result<Value, Fault> {
    let (l, b): (Vec<f64>, Vec<f64>) = (floats(l)?, floats(b)?);
    let Some(n) = square(l.len(), size(n)?) else {
        return Ok(err(NOT_SQUARE, Vec::new()));
    };
    match (CholeskyF64 { n, l }).solve(&b) {
        Ok(x) => ok_floats(&x),
        Err(SolverError::DimensionMismatch { .. }) => Ok(err(WRONG_LENGTH, Vec::new())),
        Err(_) => Err(bad("`cholesky_solve` gave an error it does not have")),
    }
}

/// `cholesky_f32 a n`: as `cholesky`, on f32. The sums are kept in f64
/// and each entry of the factor is rounded to f32. A pivot that is zero
/// or negative gives `NotPositiveDefinite`; a NaN pivot does not, and
/// gives a factor with NaN in it.
pub(crate) fn cholesky_f32(a: &Value, n: &Value) -> Result<Value, Fault> {
    let a: Vec<f32> = floats(a)?;
    let Some(n) = square(a.len(), size(n)?) else {
        return Ok(err(NOT_SQUARE, Vec::new()));
    };
    match cholesky_of_f32(&a, n) {
        Ok(factor) => ok_floats(&factor.l),
        Err(SolverError::NotPositiveDefinite(j)) => {
            Ok(err(NOT_POSITIVE_DEFINITE, vec![Value::Nat(j as u64)]))
        }
        Err(_) => Err(bad(
            "`cholesky_f32` refused a matrix of the length it was checked to have",
        )),
    }
}

/// `cholesky_solve_f32 l n b`: as `cholesky_solve`, on f32.
pub(crate) fn cholesky_solve_f32(l: &Value, n: &Value, b: &Value) -> Result<Value, Fault> {
    let (l, b): (Vec<f32>, Vec<f32>) = (floats(l)?, floats(b)?);
    let Some(n) = square(l.len(), size(n)?) else {
        return Ok(err(NOT_SQUARE, Vec::new()));
    };
    match (CholeskyFactorization { n, l }).solve(&b) {
        Ok(x) => ok_floats(&x),
        Err(SolverError::DimensionMismatch { .. }) => Ok(err(WRONG_LENGTH, Vec::new())),
        Err(_) => Err(bad("`cholesky_solve_f32` gave an error it does not have")),
    }
}

/// The LU factors of the `n` by `n` matrix `a`, with rows swapped so the
/// largest entry of each column is its pivot; or the `Err` of the
/// primitive. A column whose pivot is below `1000 * f32::EPSILON` gives
/// `Singular` with its number.
fn factored(a: &Value, n: &Value) -> Result<Result<LuFactorization, Value>, Fault> {
    let a: Vec<f32> = floats(a)?;
    let Some(n) = square(a.len(), size(n)?) else {
        return Ok(Err(err(NOT_SQUARE, Vec::new())));
    };
    match lu_factorize(&a, n) {
        Ok(factors) => Ok(Ok(factors)),
        Err(SolverError::SingularMatrix(k)) => Ok(Err(err(SINGULAR, vec![Value::Nat(k as u64)]))),
        Err(_) => Err(bad(
            "an LU built-in refused a matrix of the length it was checked to have",
        )),
    }
}

/// `lu_solve a n b`: the `x` with `a * x = b`, by LU with row swaps.
pub(crate) fn lu_solve(a: &Value, n: &Value, b: &Value) -> Result<Value, Fault> {
    let b: Vec<f32> = floats(b)?;
    let factors = match factored(a, n)? {
        Ok(factors) => factors,
        Err(refused) => return Ok(refused),
    };
    match factors.solve(&b) {
        Ok(x) => ok_floats(&x),
        Err(SolverError::DimensionMismatch { .. }) => Ok(err(WRONG_LENGTH, Vec::new())),
        Err(_) => Err(bad("`lu_solve` gave an error it does not have")),
    }
}

/// `lu_l a n`, `lu_u a n` and `lu_p a n`: the `L`, `U` and `P` of
/// `P * a = L * U`, each `n` by `n` in rows. `L` has ones on its
/// diagonal, and `P` is the row swaps as a matrix of zeros and ones.
fn lu_part(a: &Value, n: &Value, part: fn(&LuFactorization) -> Vec<f32>) -> Result<Value, Fault> {
    match factored(a, n)? {
        Ok(factors) => ok_floats(&part(&factors)),
        Err(refused) => Ok(refused),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            Value::Variant(OK, fields) => Some(floats(&fields.0[0]).unwrap()),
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
            Value::Variant(ERR, f) => match &f.0[0] {
                Value::Variant(i, g) => (*i, g.0.len()),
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
            Value::Variant(OK, fields) => Some(floats(&fields.0[0]).unwrap()),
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
            Value::Variant(ERR, f) => match &f.0[0] {
                Value::Variant(i, g) => (*i, floats_or_nat(&g.0)),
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
            show(lu_part(&v(&[0.0; 4]), &n(2), LuFactorization::extract_p).unwrap()),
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
        assert!(internal(lu_part(&f32s, &f32s, LuFactorization::extract_l)));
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
}
