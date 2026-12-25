//! The sparse matrices by aprender-sparse.

use super::*;
use trueno_sparse::{
    knn_graph, spgemm, validate_csr_invariants, CsrMatrix, CsrPattern, KnnError, MaskedCsrMatrix,
    SparseError, SparseOps,
};

/// The variants of the prelude's `SparseError`, by index.
const BAD_OFFSETS: u32 = 0;
const BAD_COLUMNS: u32 = 1;
const VALUE_COUNT: u32 = 2;
const PRODUCT_SHAPE: u32 = 3;
const PAST_U32: u32 = 4;
const BAD_MASK: u32 = 5;
const COLUMN_MISSING: u32 = 6;

/// The variants of the prelude's `KnnError`, by index.
const NO_ROWS: u32 = 0;
const NO_DIM: u32 = 1;
const BAD_K: u32 = 2;
const POINT_COUNT: u32 = 3;
const NOT_FINITE: u32 = 4;
const DISTANCE_OVERFLOW: u32 = 5;
const TOO_MANY_EDGES: u32 = 6;

type Matrix = CsrMatrix<f32>;
type Masked = MaskedCsrMatrix<f32>;

fn refused(e: &SparseError) -> Answer {
    use SparseError as E;
    match e {
        E::InvalidOffsetsLength { .. }
        | E::NonMonotonicOffsets { .. }
        | E::NonZeroFirstOffset { .. }
        | E::OffsetNnzMismatch { .. } => no(BAD_OFFSETS),
        E::ColumnOutOfBounds { .. }
        | E::UnsortedColumnIndex { .. }
        | E::DuplicateColumnIndex { .. } => no(BAD_COLUMNS),
        E::LengthMismatch { .. } => no(VALUE_COUNT),
        E::SpMVDimensionMismatch { .. } | E::SpMVOutputDimensionMismatch { .. } => {
            no(PRODUCT_SHAPE)
        }
        E::DoesNotFit { .. } => no(PAST_U32),
        E::MaskShapeMismatch { .. } | E::MaskNotDisjoint { .. } => no(BAD_MASK),
        E::ColumnAllMissing { col } => at(COLUMN_MISSING, *col),
        E::CooLengthMismatch { .. } | E::RowOutOfBounds { .. } => panic!("no input leads to {e:?}"),
    }
}

/// What `then` makes of what the crate gave.
fn by<T>(given: Result<T, SparseError>, then: impl FnOnce(T) -> Answer) -> Answer {
    match given {
        Ok(x) => then(x),
        Err(e) => refused(&e),
    }
}

fn wide(xs: &[u32]) -> Vec<u64> {
    xs.iter().map(|x| u64::from(*x)).collect()
}

fn counts(xs: &[usize]) -> Vec<u64> {
    xs.iter().map(|x| *x as u64).collect()
}

/// The offsets, the columns and the entries of a matrix.
fn three(m: &Matrix) -> (Vec<u64>, Vec<u64>, Vec<f32>) {
    let values = m.values().to_vec();
    (wide(m.offsets()), wide(m.col_indices()), values)
}

/// The list at `k` as the crate counts, if each number has 32 bits.
fn indices(given: &Args, k: usize) -> Option<Vec<u32>> {
    let list = given.list::<u64>(k);
    list.iter().map(|x| u32::try_from(*x).ok()).collect()
}

/// Runs `then` on the matrix of the five arguments from `k` on.
fn with(given: &Args, k: usize, then: impl FnOnce(Matrix) -> Answer) -> Answer {
    let size = |k| u32::try_from(given.nat(k)).ok().map(|n| n as usize);
    let (Some(rows), Some(cols)) = (size(k), size(k + 1)) else {
        return no(PAST_U32);
    };
    let (Some(offsets), Some(columns)) = (indices(given, k + 2), indices(given, k + 3)) else {
        return no(PAST_U32);
    };
    let values = given.f32s(k + 4);
    if let Err(e) = validate_csr_invariants(rows, cols, &offsets, &columns, values.len()) {
        return refused(&e);
    }
    by(CsrMatrix::new(rows, cols, offsets, columns, values), then)
}

/// Runs `then` on the matrix and the mask that the arguments start with.
fn with_mask(given: &Args, then: impl FnOnce(&Masked) -> Answer) -> Answer {
    with(given, 0, |m| {
        let (Some(offsets), Some(columns)) = (indices(given, 5), indices(given, 6)) else {
            return no(PAST_U32);
        };
        match CsrPattern::new(m.rows(), m.cols(), offsets, columns) {
            Ok(mask) => by(MaskedCsrMatrix::new(m, Some(mask)), |m| then(&m)),
            Err(_) => no(BAD_MASK),
        }
    })
}

/// Runs the built-in `prim` if it is one of the sparse functions.
pub(super) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    let given = &Args(args);
    let means = |m: &Masked| by(m.column_means(), |xs| ok(&xs));
    Some(match prim {
        Prim::Csr => with(given, 0, |m| ok(&(m.nnz() as u64))),
        Prim::SparseIdentity if given.nat(0) >= 1 << 32 => no(PAST_U32),
        Prim::SparseIdentity => ok(&three(&CsrMatrix::identity(given.count(0)))),
        Prim::SparseDense => with(given, 0, |m| {
            // aprender would end the process if there is no room.
            let len = m.rows().saturating_mul(m.cols());
            match Vec::<f32>::new().try_reserve_exact(len) {
                Ok(()) => ok(&m.to_dense()),
                Err(_) => Err(Fault::Memory),
            }
        }),
        Prim::Spmm => with(given, 0, |m| {
            let (b, width) = (given.f32s(5), given.nat(6));
            if width >= 1 << 32 || !come_to(&[m.cols() as u64, width], b.len()) {
                return no(PRODUCT_SHAPE);
            }
            let (len, mut out) = (m.rows().saturating_mul(width as usize), Vec::new());
            if out.try_reserve_exact(len).is_err() {
                return Err(Fault::Memory);
            }
            out.resize(len, 0.0);
            by(m.spmm(1.0, &b, width as usize, 0.0, &mut out), |()| {
                ok(&out)
            })
        }),
        Prim::Spgemm => with(given, 0, |a| {
            with(given, 5, |b| match a.cols() == b.rows() {
                true => by(spgemm(&a, &b), |c| ok(&three(&c))),
                false => no(PRODUCT_SHAPE),
            })
        }),
        Prim::Masked => with_mask(given, |m| {
            ok(&(m.missing().map_or(0, CsrPattern::nnz) as u64))
        }),
        Prim::ObservedCounts => with_mask(given, |m| ok(&counts(&m.column_observed_counts()))),
        Prim::ColumnMeans => with_mask(given, means),
        Prim::SparseColumnMeans => with(given, 0, |m| {
            by(MaskedCsrMatrix::unmasked(m), |m| means(&m))
        }),
        Prim::FilterColumns => with_mask(given, |m| {
            by(m.filter_columns(given.count(7)), |(kept, columns)| {
                let (offsets, cols, values) = three(kept.values());
                let mask = kept.missing().expect("the mask it was given");
                let (off, col) = (wide(mask.offsets()), wide(mask.col_indices()));
                ok(&(counts(&columns), offsets, cols, values, off, col))
            })
        }),
        Prim::KnnGraph => {
            let (points, n, dim, k) = (given.f32s(0), given.nat(1), given.nat(2), given.nat(3));
            if n == 0 {
                return Some(no(NO_ROWS));
            } else if dim == 0 {
                return Some(no(NO_DIM));
            } else if k == 0 || k >= n {
                return Some(no(BAD_K));
            } else if !come_to(&[n, dim], points.len()) {
                return Some(no(POINT_COUNT));
            } else if u128::from(n) * u128::from(k) >= 1 << 32 {
                return Some(no(TOO_MANY_EDGES));
            }
            match knn_graph(&points, n as usize, dim as usize, k as usize) {
                Ok(graph) => ok(&three(&graph)),
                Err(KnnError::NonFinite { index }) => at(NOT_FINITE, index),
                Err(KnnError::DistanceOverflow { row }) => at(DISTANCE_OVERFLOW, row),
                Err(e) => panic!("no input leads to {e:?}"),
            }
        }
        _ => return None,
    })
}

/// The errors that no arguments of a built-in lead to.
#[test]
fn each_error_of_the_crate_has_a_form() {
    let show = |given: Answer| given.map(|v| super::super::show(&v));
    let fits_not = SparseError::DoesNotFit {
        what: "an offset",
        value: 0,
        position: 0,
    };
    assert_eq!(show(refused(&fits_not)), show(no(PAST_U32)));
    let other_shape = SparseError::MaskShapeMismatch {
        matrix_rows: 0,
        matrix_cols: 0,
        mask_rows: 0,
        mask_cols: 0,
    };
    assert_eq!(show(refused(&other_shape)), show(no(BAD_MASK)));
}

#[test]
#[should_panic(expected = "no input leads to")]
fn an_error_of_a_form_not_built_is_not_answered() {
    let _ = refused(&SparseError::CooLengthMismatch {
        row_len: 0,
        col_len: 0,
        val_len: 0,
    });
}
