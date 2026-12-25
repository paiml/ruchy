//! The sparse matrices by aprender-sparse.

use super::*;
use trueno_sparse::{
    knn_graph, spgemm, validate_csr_invariants, CsrMatrix, CsrPattern, KnnError, MaskedCsrMatrix,
    SparseError, SparseOps,
};

/// The variants of `SparseError`, by index.
const BAD_OFFSETS: u32 = 0;
const BAD_COLUMNS: u32 = 1;
const VALUE_COUNT: u32 = 2;
const PRODUCT_SHAPE: u32 = 3;
const PAST_U32: u32 = 4;
const BAD_MASK: u32 = 5;
const COLUMN_MISSING: u32 = 6;

/// The variants of `KnnError`, by index.
const NO_ROWS: u32 = 0;
const NO_DIM: u32 = 1;
const BAD_K: u32 = 2;
const POINT_COUNT: u32 = 3;
const NOT_FINITE: u32 = 4;
const DISTANCE_OVERFLOW: u32 = 5;
const TOO_MANY_EDGES: u32 = 6;

/// A value of the language, or the `Err` the built-in gives instead.
type Checked<T> = Result<Result<T, Value>, Fault>;

type Matrix = CsrMatrix<f32>;
type Masked = MaskedCsrMatrix<f32>;

/// Runs the built-in `prim` if it is one of the sparse functions.
/// `args` has as many values as the built-in takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    Some(match prim {
        Prim::Csr => csr(args),
        Prim::SparseIdentity => identity(&args[0]),
        Prim::SparseDense => dense(args),
        Prim::Spmm => spmm(args),
        Prim::Spgemm => product(args),
        Prim::Masked => with_mask(args, |m| {
            let cells = m.missing().map_or(0, CsrPattern::nnz);
            Ok(variant(OK, vec![Value::Nat(cells as u64)]))
        }),
        Prim::ObservedCounts => with_mask(args, observed),
        Prim::FilterColumns => with_mask(args, |m| filter(m, &args[7])),
        Prim::ColumnMeans => with_mask(args, means),
        Prim::SparseColumnMeans => plain_means(args),
        Prim::KnnGraph => knn(args),
        _ => return None,
    })
}

/// `Err` of a variant that has no field.
fn no(index: u32) -> Value {
    err(index, Vec::new())
}

/// What a built-in gives for an error of aprender.
fn refused(e: &SparseError) -> Answer {
    use SparseError as E;
    Ok(match e {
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
        E::ColumnAllMissing { col } => err(COLUMN_MISSING, vec![Value::Nat(*col as u64)]),
        E::CooLengthMismatch { .. } | E::RowOutOfBounds { .. } => {
            return Err(bad(
                "a sparse built-in got an error of a form it does not build",
            ))
        }
    })
}

/// A count as the host counts, or `None` if it is 2^32 or more.
fn dim(v: &Value) -> Result<Option<usize>, Fault> {
    Ok(u32::try_from(size(v)?)
        .ok()
        .and_then(|n| usize::try_from(n).ok()))
}

/// Offsets or columns in the 32-bit form, or `None` if one is 2^32 or
/// more.
fn indices(v: &Value) -> Result<Option<Vec<u32>>, Fault> {
    let Value::Agg(items) = v else {
        return Err(bad("a sparse built-in given indices that are not a vector"));
    };
    let mut out = Vec::new();
    out.try_reserve_exact(items.len())
        .map_err(|_| Fault::Memory)?;
    for item in items.as_slice() {
        let Ok(n) = u32::try_from(size(item)?) else {
            return Ok(None);
        };
        out.push(n);
    }
    Ok(Some(out))
}

/// The five values of a matrix, in the 32-bit form and not yet checked.
struct Parts {
    rows: usize,
    cols: usize,
    offsets: Vec<u32>,
    columns: Vec<u32>,
    values: Vec<f32>,
}

fn parts(args: &[Value]) -> Checked<Parts> {
    let values: Vec<f32> = floats(&args[4])?;
    let (rows, cols) = (dim(&args[0])?, dim(&args[1])?);
    let (offsets, columns) = (indices(&args[2])?, indices(&args[3])?);
    let (Some(rows), Some(cols), Some(offsets), Some(columns)) = (rows, cols, offsets, columns)
    else {
        return Ok(Err(no(PAST_U32)));
    };
    Ok(Ok(Parts {
        rows,
        cols,
        offsets,
        columns,
        values,
    }))
}

/// The matrix of the five values `args` starts with, as `CsrMatrix::new`
/// checks them.
fn matrix(args: &[Value]) -> Checked<Matrix> {
    let p = match parts(args)? {
        Ok(p) => p,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match CsrMatrix::new(p.rows, p.cols, p.offsets, p.columns, p.values) {
        Ok(m) => Ok(Ok(m)),
        Err(e) => refused(&e).map(Err),
    }
}

/// A vector of `Nat`.
fn nats(xs: impl ExactSizeIterator<Item = u64>) -> Answer {
    let mut out = Vec::new();
    out.try_reserve_exact(xs.len()).map_err(|_| Fault::Memory)?;
    out.extend(xs.map(Value::Nat));
    Ok(Value::agg(out))
}

fn narrow(xs: &[u32]) -> Answer {
    nats(xs.iter().map(|&n| u64::from(n)))
}

/// The offsets, columns and entries of a matrix.
fn three(m: &Matrix) -> Result<Vec<Value>, Fault> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(m.nnz())
        .map_err(|_| Fault::Memory)?;
    values.extend(m.values().iter().map(|x| x.value()));
    Ok(vec![
        narrow(m.offsets())?,
        narrow(m.col_indices())?,
        Value::agg(values),
    ])
}

/// `Ok (offsets, columns, entries)` of a matrix.
fn ok_matrix(m: &Matrix) -> Answer {
    Ok(variant(OK, vec![Value::agg(three(m)?)]))
}

/// `csr rows cols offsets columns entries`: the number of stored
/// entries, if the five values are a matrix.
///
/// `PastU32` if a count, an offset or a column is 2^32 or more. Then
/// `BadOffsets` unless there are `rows + 1` offsets that start at 0,
/// never decrease, and end at the number of columns given; `ValueCount`
/// unless there are as many entries as columns given; `BadColumns`
/// unless every column is below `cols` and the columns of a row
/// increase.
fn csr(args: &[Value]) -> Answer {
    let p = match parts(args)? {
        Ok(p) => p,
        Err(refusal) => return Ok(refusal),
    };
    if let Err(e) = validate_csr_invariants(p.rows, p.cols, &p.offsets, &p.columns, p.values.len())
    {
        return refused(&e);
    }
    match CsrMatrix::new(p.rows, p.cols, p.offsets, p.columns, p.values) {
        Ok(m) => Ok(variant(OK, vec![Value::Nat(m.nnz() as u64)])),
        Err(e) => refused(&e),
    }
}

/// `sparse_identity n`: the `n` by `n` matrix with 1.0 on its diagonal.
/// `PastU32` if `n` is 2^32 or more.
fn identity(n: &Value) -> Answer {
    let Some(n) = dim(n)? else {
        return Ok(no(PAST_U32));
    };
    // n + 1 offsets, n columns and n entries.
    room(n.saturating_mul(3).saturating_add(1))?;
    ok_matrix(&CsrMatrix::identity(n))
}

/// `sparse_dense rows cols offsets columns entries`: the matrix in
/// row-major order, with 0.0 where nothing is stored. The errors of
/// `csr`.
fn dense(args: &[Value]) -> Answer {
    let m = match matrix(args)? {
        Ok(m) => m,
        Err(refusal) => return Ok(refusal),
    };
    room(m.rows().saturating_mul(m.cols()))?;
    ok_floats(&m.to_dense())
}

/// `spmm rows cols offsets columns entries b b_cols`: the product of the
/// matrix and the dense matrix `b`, which is row-major with `cols` rows
/// and `b_cols` columns. The result is row-major with `rows` rows and
/// `b_cols` columns. Each element is the sum, in f32 from +0.0, of the
/// products of the stored entries of its row, in column order.
///
/// The errors of `csr`; `ProductShape` if `b` has not `cols * b_cols`
/// numbers or `b_cols` is 2^32 or more.
fn spmm(args: &[Value]) -> Answer {
    let a = match matrix(args)? {
        Ok(a) => a,
        Err(refusal) => return Ok(refusal),
    };
    let b: Vec<f32> = floats(&args[5])?;
    let b_cols = match dim(&args[6])? {
        Some(n) if a.cols().checked_mul(n) == Some(b.len()) => n,
        _ => return Ok(no(PRODUCT_SHAPE)),
    };
    let len = a.rows().saturating_mul(b_cols);
    let mut c: Vec<f32> = Vec::new();
    c.try_reserve_exact(len).map_err(|_| Fault::Memory)?;
    c.resize(len, 0.0);
    match a.spmm(1.0, &b, b_cols, 0.0, &mut c) {
        Ok(()) => ok_floats(&c),
        Err(e) => refused(&e),
    }
}

/// `spgemm` of two matrices, five values each: their product as a
/// matrix of the rows of the first and the columns of the second. An
/// element is the sum, in f32 from +0.0, of the products that reach it,
/// taken over the entries of the row of the first matrix in order and,
/// for each, the entries of that row of the second. It is stored unless
/// no product reached it or the sum is equal to 0; a NaN is stored.
///
/// The errors of `csr` for either matrix; `ProductShape` unless the
/// first has as many columns as the second has rows.
fn product(args: &[Value]) -> Answer {
    let a = match matrix(args)? {
        Ok(a) => a,
        Err(refusal) => return Ok(refusal),
    };
    let b = match matrix(&args[5..])? {
        Ok(b) => b,
        Err(refusal) => return Ok(refusal),
    };
    if a.cols() != b.rows() {
        return Ok(no(PRODUCT_SHAPE));
    }
    // aprender works in a row of b.cols() floats and as many flags.
    room(b.cols().saturating_mul(2))?;
    match spgemm(&a, &b) {
        Ok(c) => ok_matrix(&c),
        Err(e) => refused(&e),
    }
}

/// Runs `then` on the matrix of the first five values with the mask of
/// the next two.
///
/// The errors of `csr` for the matrix; `PastU32` if an offset or a
/// column of the mask is 2^32 or more; `BadMask` unless the mask is the
/// offsets and columns of a matrix of the same shape and names no cell
/// that holds an entry.
fn with_mask(args: &[Value], then: impl FnOnce(&Masked) -> Answer) -> Answer {
    let m = match matrix(args)? {
        Ok(m) => m,
        Err(refusal) => return Ok(refusal),
    };
    let (offsets, columns) = (indices(&args[5])?, indices(&args[6])?);
    let (Some(offsets), Some(columns)) = (offsets, columns) else {
        return Ok(no(PAST_U32));
    };
    let Ok(mask) = CsrPattern::new(m.rows(), m.cols(), offsets, columns) else {
        return Ok(no(BAD_MASK));
    };
    match MaskedCsrMatrix::new(m, Some(mask)) {
        Ok(m) => then(&m),
        Err(e) => refused(&e),
    }
}

/// `observed_counts matrix mask`: for each column, the number of its
/// cells that the mask does not name.
fn observed(m: &Masked) -> Answer {
    room(m.cols().saturating_mul(2))?;
    let counts = m.column_observed_counts();
    Ok(variant(OK, vec![nats(counts.iter().map(|&n| n as u64))?]))
}

/// `column_means matrix mask`: for each column, the f64 sum of its
/// stored entries from row 0 on, divided by its observed count.
/// `ColumnMissing c` for the first column `c` with no observed cell.
fn means(m: &Masked) -> Answer {
    // A count and a sum for each column.
    room(m.cols().saturating_mul(4))?;
    match m.column_means() {
        Ok(xs) => ok_floats(&xs),
        Err(e) => refused(&e),
    }
}

/// `filter_columns matrix mask least`: the columns with `least` or more
/// observed cells. The result is the old indices of the kept columns,
/// the three values of the matrix of those columns, and the two of its
/// mask; the matrix has the same rows and as many columns as were kept.
fn filter(m: &Masked, least: &Value) -> Answer {
    // A count is below 2^32, so a larger `least` keeps no column.
    let least = usize::try_from(size(least)?).unwrap_or(usize::MAX);
    // A count, a kept index and a new index for each column.
    room(m.cols().saturating_mul(6))?;
    let (kept, columns) = match m.filter_columns(least) {
        Ok(both) => both,
        Err(e) => return refused(&e),
    };
    let mask = kept
        .missing()
        .ok_or_else(|| bad("filter_columns dropped the mask it was given"))?;
    let mut out = vec![nats(columns.iter().map(|&c| c as u64))?];
    out.extend(three(kept.values())?);
    out.push(narrow(mask.offsets())?);
    out.push(narrow(mask.col_indices())?);
    Ok(variant(OK, vec![Value::agg(out)]))
}

/// `sparse_column_means rows cols offsets columns entries`: the means of
/// the columns of a matrix with no missing cell: the f64 sum of the
/// stored entries of a column divided by `rows`. The errors of `csr`;
/// `ColumnMissing 0` if there is a column and no row.
fn plain_means(args: &[Value]) -> Answer {
    let m = match matrix(args)? {
        Ok(m) => m,
        Err(refusal) => return Ok(refusal),
    };
    match MaskedCsrMatrix::unmasked(m) {
        Ok(m) => means(&m),
        Err(e) => refused(&e),
    }
}

/// `knn_graph points n dim k`: the graph of the `k` nearest other
/// points of each of `n` points of `dim` coordinates, as an `n` by `n`
/// matrix. Row `i` stores, for each of its neighbours `j`, the squared
/// distance: the f32 sum from +0.0, from the first coordinate on, of
/// the squares of the differences. Of two points as far, the one of
/// lower index is the nearer.
///
/// `NoRows` if `n` is 0, then `NoDim` if `dim` is 0, then `BadK` unless
/// `1 <= k < n`, then `PointCount` unless there are `n * dim`
/// coordinates, then `TooManyEdges` if `n * k` is 2^32 or more.
/// `NotFinite i` for the first coordinate `i` that is a NaN or an
/// infinity, and `DistanceOverflow i` for the first point `i` with a
/// distance that is not finite.
fn knn(args: &[Value]) -> Answer {
    let points: Vec<f32> = floats(&args[0])?;
    let (n, dim, k) = (size(&args[1])?, size(&args[2])?, size(&args[3])?);
    let refusal = if n == 0 {
        NO_ROWS
    } else if dim == 0 {
        NO_DIM
    } else if k == 0 || k >= n {
        BAD_K
    } else if n.checked_mul(dim) != Some(points.len() as u64) {
        POINT_COUNT
    } else if n.checked_mul(k).is_none_or(|e| u32::try_from(e).is_err()) {
        TOO_MANY_EDGES
    } else {
        // n * dim is the number of points and k < n, so the three fit.
        return nearest(&points, n as usize, dim as usize, k as usize);
    };
    Ok(no(refusal))
}

fn nearest(points: &[f32], n: usize, dim: usize, k: usize) -> Answer {
    // A column and a distance for each edge.
    room(n.saturating_mul(k).saturating_mul(2))?;
    match knn_graph(points, n, dim, k) {
        Ok(graph) => ok_matrix(&graph),
        Err(KnnError::NonFinite { index }) => Ok(err(NOT_FINITE, vec![Value::Nat(index as u64)])),
        Err(KnnError::DistanceOverflow { row }) => {
            Ok(err(DISTANCE_OVERFLOW, vec![Value::Nat(row as u64)]))
        }
        Err(_) => Err(bad("knn_graph refused arguments that were checked")),
    }
}

/// The errors that no arguments of a built-in lead to.
#[test]
fn each_error_of_the_crate_has_a_form() {
    let refused = |e: &SparseError| refused(e).map(|v| super::super::show(&v));
    let error = |which: u32| Ok(super::super::show(&no(which)));
    assert!(refused(&SparseError::CooLengthMismatch {
        row_len: 0,
        col_len: 0,
        val_len: 0
    })
    .is_err());
    let fits_not = SparseError::DoesNotFit {
        what: "an offset",
        value: 0,
        position: 0,
    };
    assert_eq!(refused(&fits_not), error(PAST_U32));
    let other_shape = SparseError::MaskShapeMismatch {
        matrix_rows: 0,
        matrix_cols: 0,
        mask_rows: 0,
        mask_cols: 0,
    };
    assert_eq!(refused(&other_shape), error(BAD_MASK));
}
