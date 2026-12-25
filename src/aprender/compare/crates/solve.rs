//! The dense solvers by aprender-solve.

use super::*;
use trueno_solve::{
    cholesky as cholesky_of_f32, cholesky_f64, lu_factorize, qr_factorize, symm, syr2k, syrk, trmm,
    trsm, CholeskyF64, CholeskyFactorization, DiagonalType, LuFactorization, QrFactorization,
    SolverError, TriangularSide,
};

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
        _ => return fft::call(prim, args),
    })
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
