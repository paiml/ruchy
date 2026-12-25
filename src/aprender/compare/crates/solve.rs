//! The dense solvers by aprender-solve.

use super::*;
use trueno_solve::{
    cholesky, cholesky_f64, lu_factorize, qr_factorize, symm, syr2k, syrk, trmm, trsm, CholeskyF64,
    CholeskyFactorization, DiagonalType, SolverError, TriangularSide,
};

/// The variants of `SolveError`, by index.
const NOT_SQUARE: u32 = 0;
const NOT_POSITIVE_DEFINITE: u32 = 1;
const WRONG_LENGTH: u32 = 2;
const SINGULAR: u32 = 3;
const NOT_TALL: u32 = 4;

/// What a built-in gives for what the crate gave.
fn by<T: Number>(given: Result<Vec<T>, SolverError>) -> Answer {
    match given {
        Ok(x) => ok(&x),
        Err(SolverError::NotPositiveDefinite(k)) => at(NOT_POSITIVE_DEFINITE, k),
        Err(SolverError::SingularMatrix(k)) => at(SINGULAR, k),
        Err(SolverError::DimensionMismatch { .. }) => no(WRONG_LENGTH),
        Err(e) => panic!("no input leads to {e:?}"),
    }
}

/// What `run` makes of `x`.
fn over(mut x: Vec<f32>, run: impl FnOnce(&mut [f32]) -> Result<(), SolverError>) -> Answer {
    by(run(&mut x).map(|()| x))
}

/// Whether `len` numbers are a `rows` by `cols` matrix. Next to a size of 0
/// the length bounds nothing, so there a size of 2^32 or more is refused.
fn shaped(len: usize, rows: u64, cols: u64) -> bool {
    let far = rows.min(cols) == 0 && rows.max(cols) >= 1 << 32;
    !far && come_to(&[rows, cols], len)
}

/// Runs the built-in `prim` if it is one of aprender's. `args` has as
/// many values as the built-in takes.
pub(in crate::aprender::compare) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    let given = Args(args);
    let (v, n) = (|k| given.f32s(k), |k| given.count(k));
    let x = |k| given.number(k);
    // The sizes of the first matrix and of the right-hand side.
    let sides = |first: usize| (given.nat(first), given.nat(first + 1));
    Some(match prim {
        Prim::Cholesky
        | Prim::CholeskySolve
        | Prim::CholeskyF32
        | Prim::CholeskySolveF32
        | Prim::LuSolve
        | Prim::LuL
        | Prim::LuU
        | Prim::LuP => {
            let Value::Agg(a) = &args[0] else {
                panic!("no matrix");
            };
            if !come_to(&[given.nat(1); 2], a.len()) {
                return Some(no(NOT_SQUARE));
            }
            let lu = || lu_factorize(&v(0), n(1));
            match prim {
                Prim::Cholesky => by(cholesky_f64(&given.list(0), n(1)).map(|f| f.l)),
                Prim::CholeskySolve => {
                    let (n, l) = (n(1), given.list(0));
                    by(CholeskyF64 { n, l }.solve(&given.list(2)))
                }
                Prim::CholeskyF32 => by(cholesky(&v(0), n(1)).map(|f| f.l)),
                Prim::CholeskySolveF32 => {
                    by(CholeskyFactorization { n: n(1), l: v(0) }.solve(&v(2)))
                }
                Prim::LuSolve => by(lu().and_then(|f| f.solve(&v(2)))),
                Prim::LuL => by(lu().map(|f| f.extract_l())),
                Prim::LuU => by(lu().map(|f| f.extract_u())),
                _ => by(lu().map(|f| f.extract_p())),
            }
        }
        Prim::Syrk => {
            let (rows, cols) = sides(1);
            if !shaped(v(0).len(), rows, cols) || !shaped(v(5).len(), rows, rows) {
                return Some(no(WRONG_LENGTH));
            }
            over(v(5), |c| syrk(&v(0), c, n(1), n(2), x(3), x(4)))
        }
        Prim::Syr2k => {
            let (rows, cols) = sides(2);
            let both = v(0).len() == v(1).len() && shaped(v(0).len(), rows, cols);
            if !both || !shaped(v(6).len(), rows, rows) {
                return Some(no(WRONG_LENGTH));
            }
            over(v(6), |c| syr2k(&v(0), &v(1), c, n(2), n(3), x(4), x(5)))
        }
        Prim::Trmm => {
            let (rows, cols) = sides(1);
            if !shaped(v(0).len(), rows, rows) || !shaped(v(4).len(), rows, cols) {
                return Some(no(WRONG_LENGTH));
            }
            over(v(4), |b| trmm(&v(0), b, n(1), n(2), x(3)))
        }
        Prim::Symm => {
            let (rows, cols) = sides(2);
            let both = v(1).len() == v(6).len() && shaped(v(6).len(), rows, cols);
            if !both || !shaped(v(0).len(), rows, rows) {
                return Some(no(WRONG_LENGTH));
            }
            over(v(6), |c| symm(&v(0), &v(1), c, n(2), n(3), x(4), x(5)))
        }
        Prim::QrR | Prim::QrQ | Prim::QrSolve => {
            let (rows, cols) = sides(1);
            if rows < cols {
                return Some(no(NOT_TALL));
            }
            if !shaped(v(0).len(), rows, cols) {
                return Some(no(WRONG_LENGTH));
            }
            let qr = qr_factorize(&v(0), n(1), n(2));
            match prim {
                Prim::QrR => by(qr.map(|f| f.extract_r())),
                // aprender would end the process if there is no room.
                Prim::QrQ if !has_room(n(1)) => Err(Fault::Memory),
                Prim::QrQ => by(qr.map(|f| f.extract_q())),
                _ => by(qr.and_then(|f| f.solve(&v(3)))),
            }
        }
        Prim::Trsm => {
            let (rows, cols) = sides(1);
            if !shaped(v(0).len(), rows, rows) || !shaped(v(5).len(), rows, cols) {
                return Some(no(WRONG_LENGTH));
            }
            // aprender would count through every column with no rows.
            if rows == 0 {
                return Some(ok(&Vec::<f32>::new()));
            }
            let first = |k: usize| matches!(args[k], Value::Variant(0, _));
            let side = [TriangularSide::Upper, TriangularSide::Lower][usize::from(first(3))];
            let ones = [DiagonalType::NonUnit, DiagonalType::Unit][usize::from(first(4))];
            by(trsm(&v(0), &v(5), n(1), n(2), side, ones).map(|solved| solved.x))
        }
        _ => return fft::call(prim, args),
    })
}

/// Whether the host has room for an `m` by `m` matrix.
fn has_room(m: usize) -> bool {
    let len = m.checked_mul(m);
    len.is_some_and(|len| Vec::<f32>::new().try_reserve_exact(len).is_ok())
}
