//! The aprender primitives of the prelude, as the interpreter calls them.
//!
//! Each function here checks what the aprender function requires before
//! it calls it, so no input makes one panic: an input that breaks the
//! requirement gives the `Err` of the primitive. What each one covers and
//! who audited it is recorded in `prelude::APRENDER`.

use crate::value::Value;
use crate::vm::Fault;
use std::rc::Rc;
use trueno_solve::{cholesky_f64, CholeskyF64, SolverError};

/// The variants of `Result`, and of `SolveError`, by index.
const OK: u32 = 0;
const ERR: u32 = 1;
const NOT_SQUARE: u32 = 0;
const NOT_POSITIVE_DEFINITE: u32 = 1;
const WRONG_LENGTH: u32 = 2;

fn bad(what: &str) -> Fault {
    Fault::Internal(what.to_string())
}

fn variant(index: u32, fields: Vec<Value>) -> Value {
    Value::Variant(index, Rc::new(crate::value::Items(fields)))
}

fn err(index: u32, fields: Vec<Value>) -> Value {
    variant(ERR, vec![variant(index, fields)])
}

/// A vector of floats, copied out of its value.
fn floats(v: &Value) -> Result<Vec<f64>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad(
            "an aprender primitive given a value that is not a vector",
        ));
    };
    let mut out = Vec::new();
    out.try_reserve_exact(items.0.len())
        .map_err(|_| Fault::Memory)?;
    for item in &items.0 {
        match item {
            Value::F64(x) => out.push(*x),
            _ => return Err(bad("an aprender primitive given a vector not of f64")),
        }
    }
    Ok(out)
}

fn size(v: &Value) -> Result<u64, Fault> {
    match v {
        Value::Nat(n) => Ok(*n),
        _ => Err(bad("an aprender primitive given a size that is not a Nat")),
    }
}

/// `Ok` of a vector of floats. A NaN is stored as the canonical one, as
/// every float of the language is.
fn ok_floats(xs: &[f64]) -> Result<Value, Fault> {
    let mut out = Vec::new();
    out.try_reserve_exact(xs.len()).map_err(|_| Fault::Memory)?;
    out.extend(
        xs.iter()
            .map(|x| Value::F64(if x.is_nan() { f64::NAN } else { *x })),
    );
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
    let a = floats(a)?;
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
    let (l, b) = (floats(l)?, floats(b)?);
    let Some(n) = square(l.len(), size(n)?) else {
        return Ok(err(NOT_SQUARE, Vec::new()));
    };
    match (CholeskyF64 { n, l }).solve(&b) {
        Ok(x) => ok_floats(&x),
        Err(SolverError::DimensionMismatch { .. }) => Ok(err(WRONG_LENGTH, Vec::new())),
        Err(_) => Err(bad("`cholesky_solve` gave an error it does not have")),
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
}
