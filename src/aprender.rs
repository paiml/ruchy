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
    cholesky as cholesky_of_f32, cholesky_f64, lu_factorize, qr_factorize, symm, syr2k, syrk, trmm,
    trsm, CholeskyF64, CholeskyFactorization, DiagonalType, LuFactorization, QrFactorization,
    SolverError, TriangularSide,
};

/// The variants of `Result`, and of `SolveError`, by index.
pub(crate) const OK: u32 = 0;
const ERR: u32 = 1;
const NOT_SQUARE: u32 = 0;
const NOT_POSITIVE_DEFINITE: u32 = 1;
const WRONG_LENGTH: u32 = 2;
const SINGULAR: u32 = 3;
const NOT_TALL: u32 = 4;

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
        Prim::Syrk | Prim::Syr2k | Prim::Trmm | Prim::Symm => update(prim, args),
        Prim::QrR => qr_part(args, |_| Ok(()), QrFactorization::extract_r),
        Prim::QrQ => qr_part(args, room_for_q, QrFactorization::extract_q),
        Prim::QrSolve => qr_solve(args),
        Prim::Trsm => solve_triangular(args),
        _ => return crate::fft::call(prim, args),
    })
}

pub(crate) fn bad(what: &str) -> Fault {
    Fault::Internal(what.to_string())
}

pub(crate) fn variant(index: u32, fields: Vec<Value>) -> Value {
    Value::Variant(index, Rc::new(crate::value::Items(fields)))
}

pub(crate) fn err(index: u32, fields: Vec<Value>) -> Value {
    variant(ERR, vec![variant(index, fields)])
}

/// A float of the language that a vector can be read as and built from.
pub(crate) trait Float: Copy {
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
pub(crate) fn floats<T: Float>(v: &Value) -> Result<Vec<T>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad(
            "an aprender primitive given a value that is not a vector",
        ));
    };
    let mut out = Vec::new();
    out.try_reserve_exact(items.len())
        .map_err(|_| Fault::Memory)?;
    for item in items.as_slice() {
        out.push(
            T::of(item).ok_or_else(|| {
                bad("an aprender primitive given a vector of another element type")
            })?,
        );
    }
    Ok(out)
}

pub(crate) fn size(v: &Value) -> Result<u64, Fault> {
    match v {
        Value::Nat(n) => Ok(*n),
        _ => Err(bad("an aprender primitive given a size that is not a Nat")),
    }
}

/// `Ok` of a vector of floats.
pub(crate) fn ok_floats<T: Float>(xs: &[T]) -> Result<Value, Fault> {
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

/// An `f32` argument that is one number.
fn float(v: &Value) -> Result<f32, Fault> {
    f32::of(v).ok_or_else(|| bad("an aprender primitive given a scale that is not an f32"))
}

/// Which variant an argument of a type with no fields is.
fn choice(v: &Value) -> Result<u32, Fault> {
    match v {
        Value::Variant(index, _) => Ok(*index),
        _ => Err(bad(
            "an aprender primitive given a choice that is not a variant",
        )),
    }
}

/// The two sizes as the host counts, if a `rows` by `cols` matrix has
/// `len` entries. Next to a size of 0 the length bounds nothing, so
/// there a size of 2^32 or more is refused: a 32-bit host cannot count
/// it, and every host must say the same.
fn shape(len: usize, rows: u64, cols: u64) -> Option<(usize, usize)> {
    if rows.min(cols) == 0 && rows.max(cols) > u64::from(u32::MAX) {
        return None;
    }
    let (rows, cols) = (usize::try_from(rows).ok()?, usize::try_from(cols).ok()?);
    (rows.checked_mul(cols)? == len).then_some((rows, cols))
}

/// The level-3 updates. Each gives the matrix that aprender writes over
/// its last argument, and `WrongLength` if a vector is not as long as
/// its two sizes say.
///
/// - `syrk a n k alpha beta c`: `alpha * a * transpose a + beta * c`,
///   with `a` `n` by `k` and `c` `n` by `n`.
/// - `syr2k a b n k alpha beta c`: `alpha * (a * transpose b +
///   b * transpose a) + beta * c`, with `a` and `b` `n` by `k`.
/// - `trmm a n nrhs alpha b`: `alpha * a * b`, reading only the lower
///   half of the `n` by `n` `a`, with `b` `n` by `nrhs`.
/// - `symm a b n m alpha beta c`: `alpha * a * b + beta * c`, with `a`
///   `n` by `n` and read whole, and `b` and `c` `n` by `m`.
fn update(prim: Prim, args: &[Value]) -> Result<Value, Fault> {
    let last = args.len() - 1;
    let mut out: Vec<f32> = floats(&args[last])?;
    let a: Vec<f32> = floats(&args[0])?;
    let wrong = || Ok(err(WRONG_LENGTH, Vec::new()));
    let done = match prim {
        Prim::Syrk => {
            let (n, k) = (size(&args[1])?, size(&args[2])?);
            let (Some((n, k)), Some(_)) = (shape(a.len(), n, k), shape(out.len(), n, n)) else {
                return wrong();
            };
            syrk(&a, &mut out, n, k, float(&args[3])?, float(&args[4])?)
        }
        Prim::Syr2k => {
            let b: Vec<f32> = floats(&args[1])?;
            let (n, k) = (size(&args[2])?, size(&args[3])?);
            let (Some((n, k)), Some(_)) = (shape(a.len(), n, k), shape(out.len(), n, n)) else {
                return wrong();
            };
            if b.len() != a.len() {
                return wrong();
            }
            syr2k(&a, &b, &mut out, n, k, float(&args[4])?, float(&args[5])?)
        }
        Prim::Trmm => {
            let (n, nrhs) = (size(&args[1])?, size(&args[2])?);
            let (Some(_), Some((n, nrhs))) = (shape(a.len(), n, n), shape(out.len(), n, nrhs))
            else {
                return wrong();
            };
            // aprender keeps the product in a second matrix of this size.
            room(out.len())?;
            trmm(&a, &mut out, n, nrhs, float(&args[3])?)
        }
        _ => {
            let b: Vec<f32> = floats(&args[1])?;
            let (n, m) = (size(&args[2])?, size(&args[3])?);
            let (Some(_), Some((n, m))) = (shape(a.len(), n, n), shape(out.len(), n, m)) else {
                return wrong();
            };
            if b.len() != out.len() {
                return wrong();
            }
            symm(&a, &b, &mut out, n, m, float(&args[4])?, float(&args[5])?)
        }
    };
    match done {
        Ok(()) => ok_floats(&out),
        Err(_) => Err(bad(
            "a level-3 built-in refused vectors of the lengths they were checked to have",
        )),
    }
}

/// Faults unless `len` more floats can be reserved now. aprender
/// allocates its results itself, and a failure there would end the
/// process.
pub(crate) fn room(len: usize) -> Result<(), Fault> {
    let mut probe: Vec<f32> = Vec::new();
    probe.try_reserve_exact(len).map_err(|_| Fault::Memory)
}

/// Room for the `m` by `m` matrix that `qr_q` gives.
fn room_for_q(m: usize) -> Result<(), Fault> {
    room(m.checked_mul(m).ok_or(Fault::Memory)?)
}

/// The Householder QR of the `m` by `n` matrix `a`, `m >= n`; or the
/// `Err` of the primitive: `NotTall` when `m < n`, checked first, and
/// `WrongLength` when `a` has not `m * n` entries.
fn qr_of(a: &Value, m: &Value, n: &Value) -> Result<Result<QrFactorization, Value>, Fault> {
    let a: Vec<f32> = floats(a)?;
    let (m, n) = (size(m)?, size(n)?);
    if m < n {
        return Ok(Err(err(NOT_TALL, Vec::new())));
    }
    let Some((m, n)) = shape(a.len(), m, n) else {
        return Ok(Err(err(WRONG_LENGTH, Vec::new())));
    };
    // aprender copies the matrix.
    room(a.len())?;
    match qr_factorize(&a, m, n) {
        Ok(factors) => Ok(Ok(factors)),
        Err(_) => Err(bad(
            "a QR built-in refused a matrix of the shape it was checked to have",
        )),
    }
}

/// `qr_r a m n`: the upper triangular `n` by `n` `R`. `qr_q a m n`: the
/// orthogonal `m` by `m` `Q`. `Q * R = a` in the first `n` columns.
fn qr_part(
    args: &[Value],
    room_for: fn(usize) -> Result<(), Fault>,
    part: fn(&QrFactorization) -> Vec<f32>,
) -> Result<Value, Fault> {
    match qr_of(&args[0], &args[1], &args[2])? {
        Ok(factors) => {
            room_for(factors.m)?;
            ok_floats(&part(&factors))
        }
        Err(refused) => Ok(refused),
    }
}

/// `qr_solve a m n b`: the `x` of `n` entries that makes `a * x` nearest
/// to `b` in least squares. `WrongLength` when `b` has not `m` entries,
/// and `Singular i` for the last row `i` of `R` whose diagonal entry is
/// below `f32::EPSILON` in size.
fn qr_solve(args: &[Value]) -> Result<Value, Fault> {
    let b: Vec<f32> = floats(&args[3])?;
    let factors = match qr_of(&args[0], &args[1], &args[2])? {
        Ok(factors) => factors,
        Err(refused) => return Ok(refused),
    };
    match factors.solve(&b) {
        Ok(x) => ok_floats(&x),
        Err(SolverError::DimensionMismatch { .. }) => Ok(err(WRONG_LENGTH, Vec::new())),
        Err(SolverError::SingularMatrix(i)) => Ok(err(SINGULAR, vec![Value::Nat(i as u64)])),
        Err(_) => Err(bad("`qr_solve` gave an error it does not have")),
    }
}

/// `trsm a n nrhs side diagonal b`: the `x` with `a * x = b`, for a
/// triangular `n` by `n` `a` and an `n` by `nrhs` `b`. `side` says which
/// half of `a` is read, and with `Ones` its diagonal is taken as ones
/// and not read. With `Stored`, the first diagonal entry met that is
/// below `f32::EPSILON` in size gives `Singular` with its row.
fn solve_triangular(args: &[Value]) -> Result<Value, Fault> {
    let (a, b): (Vec<f32>, Vec<f32>) = (floats(&args[0])?, floats(&args[5])?);
    let (n, nrhs) = (size(&args[1])?, size(&args[2])?);
    let side = match choice(&args[3])? {
        0 => TriangularSide::Lower,
        _ => TriangularSide::Upper,
    };
    let diagonal = match choice(&args[4])? {
        0 => DiagonalType::Unit,
        _ => DiagonalType::NonUnit,
    };
    let (Some(_), Some((n, nrhs))) = (shape(a.len(), n, n), shape(b.len(), n, nrhs)) else {
        return Ok(err(WRONG_LENGTH, Vec::new()));
    };
    if n == 0 {
        // Nothing to solve. aprender would still count through every
        // column, and `nrhs` has no bound when there are no rows.
        return ok_floats::<f32>(&[]);
    }
    match trsm(&a, &b, n, nrhs, side, diagonal) {
        Ok(solved) => ok_floats(&solved.x),
        Err(SolverError::SingularMatrix(i)) => Ok(err(SINGULAR, vec![Value::Nat(i as u64)])),
        Err(_) => Err(bad(
            "`trsm` refused vectors of the lengths they were checked to have",
        )),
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

    fn pick(index: u32) -> Value {
        variant(index, Vec::new())
    }

    /// What a `Result` of an f32 vector holds: the vector, or the index
    /// of the error and the `Nat` it carries.
    fn outcome(v: Value) -> Result<Vec<f32>, (u32, Option<u64>)> {
        match &v {
            Value::Variant(ERR, f) => match &f.0[0] {
                Value::Variant(i, g) => Err((*i, floats_or_nat(&g.0))),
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
