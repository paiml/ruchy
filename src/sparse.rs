//! The sparse built-ins of the prelude, over aprender's CSR matrix.
//!
//! A sparse matrix is five values: its rows and columns, `Nat`; the
//! offsets of its rows, `Vec Nat ?`, one more than it has rows; the
//! column of each stored entry, `Vec Nat ?`; and the stored entries,
//! `Vec f32 ?`. Row `i` holds the entries at `offsets[i]` up to
//! `offsets[i + 1]`, with their columns increasing. A result that is a
//! matrix is the tuple of the last three. A mask is the offsets and
//! columns of the cells that are missing.
//!
//! The products multiply and add f32 in a stated order and call no
//! function of the host math library, so a result has the same bits on
//! every host. So that a 32-bit host and a 64-bit host agree, a count or
//! an index of 2^32 or more is refused with `PastU32` on every host.

use crate::aprender::{bad, err, floats, ok_floats, room, size, variant, Float, OK};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;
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

type Answer = Result<Value, Fault>;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::equal;

    const ERR: u32 = 1;
    const TWO_32: u64 = 1 << 32;

    fn list(xs: &[u64]) -> Value {
        Value::agg(xs.iter().map(|&n| Value::Nat(n)).collect())
    }

    fn vector(xs: &[f32]) -> Value {
        Value::agg(xs.iter().map(|&x| Value::F32(x)).collect())
    }

    fn doubles(xs: &[f64]) -> Value {
        Value::agg(xs.iter().map(|&x| Value::F64(x)).collect())
    }

    fn ok(v: Value) -> Value {
        variant(OK, vec![v])
    }

    fn csr3(offsets: &[u64], columns: &[u64], values: &[f32]) -> Value {
        Value::agg(vec![list(offsets), list(columns), vector(values)])
    }

    fn mat(rows: u64, cols: u64, offsets: &[u64], columns: &[u64], values: &[f32]) -> Vec<Value> {
        vec![
            Value::Nat(rows),
            Value::Nat(cols),
            list(offsets),
            list(columns),
            vector(values),
        ]
    }

    /// The 2 by 3 matrix [[1, 0, 2], [0, 3, 0]].
    fn m23() -> Vec<Value> {
        mat(2, 3, &[0, 2, 3], &[0, 2, 1], &[1.0, 2.0, 3.0])
    }

    fn with(mut args: Vec<Value>, more: Vec<Value>) -> Vec<Value> {
        args.extend(more);
        args
    }

    /// The matrix [[1, 0, 2], [0, 3, 0]] with cells (0, 1) and (1, 0)
    /// missing.
    fn masked23() -> Vec<Value> {
        with(m23(), vec![list(&[0, 1, 2]), list(&[1, 0])])
    }

    fn run(prim: Prim, args: &[Value]) -> Value {
        assert_eq!(args.len(), prim.arity());
        match call(prim, args) {
            Some(Ok(v)) => v,
            Some(Err(Fault::Memory)) => panic!("a memory fault"),
            Some(Err(_)) => panic!("an internal fault"),
            None => panic!("not a sparse built-in"),
        }
    }

    #[track_caller]
    fn is(prim: Prim, args: &[Value], want: &Value) {
        assert_eq!(equal(&run(prim, args), want), Some(true));
    }

    /// The `Ok` value of a result, or the index of its error.
    fn outcome(v: &Value) -> Result<&Value, u32> {
        let Value::Variant(which, fields) = v else {
            panic!("not a Result");
        };
        if *which == ERR {
            let Value::Variant(index, _) = &fields.0[0] else {
                panic!("not an error");
            };
            return Err(*index);
        }
        Ok(&fields.0[0])
    }

    #[track_caller]
    fn refuses(prim: Prim, args: &[Value], index: u32) {
        assert_eq!(outcome(&run(prim, args)).err(), Some(index));
    }

    fn items(v: &Value) -> &[Value] {
        let Value::Agg(items) = v else {
            panic!("not a vector");
        };
        items.as_slice()
    }

    #[test]
    fn only_the_sparse_functions_are_run_here() {
        assert!(call(Prim::Sum, &[vector(&[1.0])]).is_none());
        assert!(call(Prim::Trace, &[]).is_none());
    }

    #[test]
    fn csr_counts_the_entries_of_a_matrix() {
        is(Prim::Csr, &m23(), &ok(Value::Nat(3)));
        is(Prim::Csr, &mat(0, 0, &[0], &[], &[]), &ok(Value::Nat(0)));
        let widest = TWO_32 - 1;
        is(
            Prim::Csr,
            &mat(1, widest, &[0, 1], &[widest - 1], &[1.0]),
            &ok(Value::Nat(1)),
        );
    }

    #[test]
    fn csr_names_what_is_wrong() {
        let v = [1.0, 2.0, 3.0];
        let bad = |offsets: &[u64], columns: &[u64], values: &[f32], index| {
            refuses(Prim::Csr, &mat(2, 3, offsets, columns, values), index);
        };
        bad(&[0, 3], &[0, 2, 1], &v, BAD_OFFSETS);
        bad(&[1, 2, 3], &[0, 2, 1], &v, BAD_OFFSETS);
        bad(&[0, 3, 2], &[0, 2, 1], &v, BAD_OFFSETS);
        bad(&[0, 2, 2], &[0, 2, 1], &v, BAD_OFFSETS);
        bad(&[0, 2, 3], &[0, 2, 1], &v[..2], VALUE_COUNT);
        bad(&[0, 2, 3], &[0, 3, 1], &v, BAD_COLUMNS);
        bad(&[0, 2, 3], &[2, 0, 1], &v, BAD_COLUMNS);
        bad(&[0, 2, 3], &[0, 0, 1], &v, BAD_COLUMNS);
        bad(&[0, 2, TWO_32], &[0, 2, 1], &v, PAST_U32);
        bad(&[0, 2, 3], &[0, TWO_32, 1], &v, PAST_U32);
        let m = |rows, cols| mat(rows, cols, &[0, 2, 3], &[0, 2, 1], &v);
        refuses(Prim::Csr, &m(TWO_32, 3), PAST_U32);
        refuses(Prim::Csr, &m(2, TWO_32), PAST_U32);
        refuses(Prim::Csr, &m(u64::MAX, 3), PAST_U32);
        refuses(Prim::SparseDense, &m(2, u64::MAX), PAST_U32);
    }

    #[test]
    fn identity_and_dense_are_exact() {
        is(
            Prim::SparseIdentity,
            &[Value::Nat(3)],
            &ok(csr3(&[0, 1, 2, 3], &[0, 1, 2], &[1.0, 1.0, 1.0])),
        );
        is(
            Prim::SparseIdentity,
            &[Value::Nat(0)],
            &ok(csr3(&[0], &[], &[])),
        );
        refuses(Prim::SparseIdentity, &[Value::Nat(TWO_32)], PAST_U32);
        is(
            Prim::SparseDense,
            &m23(),
            &ok(vector(&[1.0, 0.0, 2.0, 0.0, 3.0, 0.0])),
        );
        refuses(
            Prim::SparseDense,
            &mat(2, 3, &[0, 2, 3], &[0, 3, 1], &[1.0, 2.0, 3.0]),
            BAD_COLUMNS,
        );
    }

    #[test]
    fn spmm_adds_a_row_in_column_order() {
        let b = vector(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let two = |b: &Value, b_cols| with(m23(), vec![b.clone(), Value::Nat(b_cols)]);
        is(
            Prim::Spmm,
            &two(&b, 2),
            &ok(vector(&[11.0, 14.0, 9.0, 12.0])),
        );
        refuses(Prim::Spmm, &two(&b, 3), PRODUCT_SHAPE);
        refuses(Prim::Spmm, &two(&b, TWO_32), PRODUCT_SHAPE);
        refuses(Prim::Spmm, &two(&vector(&[1.0]), 2), PRODUCT_SHAPE);
        let bad = mat(2, 3, &[0, 3, 2], &[0, 2, 1], &[1.0, 2.0, 3.0]);
        refuses(Prim::Spmm, &with(bad, vec![b, Value::Nat(2)]), BAD_OFFSETS);

        // 1e8 + 1 is 1e8 in f32, so the order of the sum shows.
        let ones = vec![vector(&[1.0, 1.0, 1.0]), Value::Nat(1)];
        let row = |values: &[f32]| with(mat(1, 3, &[0, 3], &[0, 1, 2], values), ones.clone());
        is(Prim::Spmm, &row(&[1e8, 1.0, -1e8]), &ok(vector(&[0.0])));
        is(Prim::Spmm, &row(&[1e8, -1e8, 1.0]), &ok(vector(&[1.0])));
        let none = with(mat(0, 3, &[0], &[], &[]), ones);
        is(Prim::Spmm, &none, &ok(vector(&[])));
    }

    #[test]
    fn spgemm_leaves_out_exact_zeros_only() {
        let eye = mat(3, 3, &[0, 1, 2, 3], &[0, 1, 2], &[1.0, 1.0, 1.0]);
        is(
            Prim::Spgemm,
            &with(m23(), eye),
            &ok(csr3(&[0, 2, 3], &[0, 2, 1], &[1.0, 2.0, 3.0])),
        );
        refuses(Prim::Spgemm, &with(m23(), m23()), PRODUCT_SHAPE);
        let one = |x: f32| mat(1, 1, &[0, 1], &[0], &[x]);
        is(
            Prim::Spgemm,
            &with(one(1e-20), one(1.0)),
            &ok(csr3(&[0, 1], &[0], &[1e-20])),
        );
        let row = mat(1, 2, &[0, 2], &[0, 1], &[1.0, 1.0]);
        let column = mat(2, 1, &[0, 1, 2], &[0, 0], &[1.0, -1.0]);
        is(
            Prim::Spgemm,
            &with(row, column),
            &ok(csr3(&[0, 0], &[], &[])),
        );
        let bad = mat(1, 1, &[0, 1], &[1], &[1.0]);
        refuses(Prim::Spgemm, &with(one(1.0), bad.clone()), BAD_COLUMNS);
        refuses(Prim::Spgemm, &with(bad, one(1.0)), BAD_COLUMNS);
    }

    #[test]
    fn a_nan_in_a_result_is_the_canonical_one() {
        let odd = f32::from_bits(0xFFC0_0001);
        let one = |x: f32| mat(1, 1, &[0, 1], &[0], &[x]);
        let bits = |v: &Value| match v {
            Value::F32(x) => x.to_bits(),
            _ => panic!("not an f32"),
        };
        let got = run(Prim::Spgemm, &with(one(odd), one(1.0)));
        let entries = &items(outcome(&got).unwrap())[2];
        assert_eq!(bits(&items(entries)[0]), f32::NAN.to_bits());
        let got = run(Prim::SparseDense, &one(odd));
        assert_eq!(bits(&items(outcome(&got).unwrap())[0]), f32::NAN.to_bits());
    }

    #[test]
    fn a_mask_names_the_missing_cells() {
        is(Prim::Masked, &masked23(), &ok(Value::Nat(2)));
        is(Prim::ObservedCounts, &masked23(), &ok(list(&[1, 1, 2])));
        is(
            Prim::ColumnMeans,
            &masked23(),
            &ok(doubles(&[1.0, 3.0, 1.0])),
        );
        let mask =
            |offsets: &[u64], columns: &[u64]| with(m23(), vec![list(offsets), list(columns)]);
        // On a cell that holds an entry.
        refuses(Prim::Masked, &mask(&[0, 1, 1], &[0]), BAD_MASK);
        // Not the offsets of two rows.
        refuses(Prim::ObservedCounts, &mask(&[0, 1], &[1]), BAD_MASK);
        refuses(Prim::ColumnMeans, &mask(&[0, 1, 1], &[3]), BAD_MASK);
        refuses(Prim::Masked, &mask(&[0, 1, 1], &[TWO_32]), PAST_U32);
        refuses(Prim::Masked, &mask(&[0, TWO_32, 1], &[1]), PAST_U32);
        let bad = mat(2, 3, &[0, 2, 3], &[0, 2, 1], &[1.0]);
        refuses(
            Prim::Masked,
            &with(bad, vec![list(&[0, 0, 0]), list(&[])]),
            VALUE_COUNT,
        );
    }

    #[test]
    fn a_column_with_no_observed_cell_has_no_mean() {
        let lone = with(
            mat(1, 2, &[0, 1], &[0], &[5.0]),
            vec![list(&[0, 1]), list(&[1])],
        );
        let got = run(Prim::ColumnMeans, &lone);
        let want = err(COLUMN_MISSING, vec![Value::Nat(1)]);
        assert_eq!(equal(&got, &want), Some(true));
        is(
            Prim::SparseColumnMeans,
            &m23(),
            &ok(doubles(&[0.5, 1.5, 1.0])),
        );
        let got = run(Prim::SparseColumnMeans, &mat(0, 1, &[0], &[], &[]));
        let want = err(COLUMN_MISSING, vec![Value::Nat(0)]);
        assert_eq!(equal(&got, &want), Some(true));
        refuses(
            Prim::SparseColumnMeans,
            &mat(2, 3, &[1, 2, 3], &[0, 2, 1], &[1.0, 2.0, 3.0]),
            BAD_OFFSETS,
        );
    }

    #[test]
    fn filter_columns_keeps_the_matrix_and_its_mask_together() {
        let least = |n| with(masked23(), vec![Value::Nat(n)]);
        let kept = Value::agg(vec![
            list(&[2]),
            list(&[0, 1, 1]),
            list(&[0]),
            vector(&[2.0]),
            list(&[0, 0, 0]),
            list(&[]),
        ]);
        is(Prim::FilterColumns, &least(2), &ok(kept));
        let all = Value::agg(vec![
            list(&[0, 1, 2]),
            list(&[0, 2, 3]),
            list(&[0, 2, 1]),
            vector(&[1.0, 2.0, 3.0]),
            list(&[0, 1, 2]),
            list(&[1, 0]),
        ]);
        is(Prim::FilterColumns, &least(0), &ok(all));
        let none = Value::agg(vec![
            list(&[]),
            list(&[0, 0, 0]),
            list(&[]),
            vector(&[]),
            list(&[0, 0, 0]),
            list(&[]),
        ]);
        is(Prim::FilterColumns, &least(3), &ok(none.clone()));
        is(Prim::FilterColumns, &least(u64::MAX), &ok(none));
    }

    #[test]
    fn knn_graph_gives_the_nearest_points() {
        let graph = |points: &[f32], n, dim, k| {
            vec![
                vector(points),
                Value::Nat(n),
                Value::Nat(dim),
                Value::Nat(k),
            ]
        };
        is(
            Prim::KnnGraph,
            &graph(&[0.0, 1.0, 3.0, 7.0], 4, 1, 1),
            &ok(csr3(
                &[0, 1, 2, 3, 4],
                &[1, 0, 1, 2],
                &[1.0, 1.0, 4.0, 16.0],
            )),
        );
        // Point 1 is as far from point 0 as from point 2.
        is(
            Prim::KnnGraph,
            &graph(&[0.0, 1.0, 2.0], 3, 1, 1),
            &ok(csr3(&[0, 1, 2, 3], &[1, 0, 1], &[1.0, 1.0, 1.0])),
        );
        let x = [0.0, 1.0];
        refuses(Prim::KnnGraph, &graph(&x, 0, 0, 0), NO_ROWS);
        refuses(Prim::KnnGraph, &graph(&x, 2, 0, 0), NO_DIM);
        refuses(Prim::KnnGraph, &graph(&x, 2, 1, 0), BAD_K);
        refuses(Prim::KnnGraph, &graph(&x, 2, 1, 2), BAD_K);
        refuses(Prim::KnnGraph, &graph(&x, 3, 1, 1), POINT_COUNT);
        refuses(Prim::KnnGraph, &graph(&x, u64::MAX, 2, 1), POINT_COUNT);
        let many = vec![0.0; 70_000];
        refuses(
            Prim::KnnGraph,
            &graph(&many, 70_000, 1, 69_999),
            TOO_MANY_EDGES,
        );
        let got = run(Prim::KnnGraph, &graph(&[0.0, f32::NAN], 2, 1, 1));
        let want = err(NOT_FINITE, vec![Value::Nat(1)]);
        assert_eq!(equal(&got, &want), Some(true));
        let got = run(Prim::KnnGraph, &graph(&[f32::MAX, -f32::MAX], 2, 1, 1));
        let want = err(DISTANCE_OVERFLOW, vec![Value::Nat(0)]);
        assert_eq!(equal(&got, &want), Some(true));
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_an_internal_fault() {
        let internal = |prim, args: &[Value]| {
            assert!(matches!(call(prim, args), Some(Err(Fault::Internal(_)))));
        };
        let (n, s, v) = (Value::Nat(1), list(&[0, 1]), vector(&[1.0]));
        let m = |i: usize, wrong: &Value| {
            let mut args = mat(1, 1, &[0, 1], &[0], &[1.0]);
            args[i] = wrong.clone();
            args
        };
        internal(Prim::Csr, &m(0, &v));
        internal(Prim::Csr, &m(1, &s));
        internal(Prim::Csr, &m(2, &n));
        internal(Prim::Csr, &m(3, &v));
        internal(Prim::Csr, &m(4, &s));
        internal(Prim::Csr, &m(4, &n));
        internal(Prim::SparseIdentity, std::slice::from_ref(&v));
        internal(Prim::Spmm, &with(m(0, &n), vec![s.clone(), n.clone()]));
        internal(Prim::Spmm, &with(m(0, &n), vec![v.clone(), v.clone()]));
        internal(Prim::Masked, &with(m(0, &n), vec![n.clone(), s.clone()]));
        internal(
            Prim::FilterColumns,
            &with(m(0, &n), vec![list(&[0, 0]), list(&[]), v.clone()]),
        );
        internal(
            Prim::KnnGraph,
            &[s.clone(), n.clone(), n.clone(), n.clone()],
        );
        internal(Prim::KnnGraph, &[v.clone(), v.clone(), n.clone(), n]);
        assert!(refused(&SparseError::CooLengthMismatch {
            row_len: 0,
            col_len: 0,
            val_len: 0
        })
        .is_err());
        assert_eq!(
            outcome(
                &refused(&SparseError::DoesNotFit {
                    what: "an offset",
                    value: 0,
                    position: 0
                })
                .unwrap_or(Value::Nat(0))
            )
            .err(),
            Some(PAST_U32)
        );
        assert_eq!(
            outcome(
                &refused(&SparseError::MaskShapeMismatch {
                    matrix_rows: 0,
                    matrix_cols: 0,
                    mask_rows: 0,
                    mask_cols: 0
                })
                .unwrap_or(Value::Nat(0))
            )
            .err(),
            Some(BAD_MASK)
        );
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
        fn float(&mut self) -> f32 {
            match self.below(16) {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::MAX,
                3 => f32::from_bits(self.next() as u32),
                _ => self.small(),
            }
        }

        fn small(&mut self) -> f32 {
            (self.below(2001) as f32 - 1000.0) / 8.0
        }

        /// A count that no built-in takes: 2^32 or more.
        fn huge(&mut self) -> u64 {
            [TWO_32, TWO_32 + 1, u64::MAX][self.below(3) as usize]
        }

        /// An index that is wrong where it is put: small, the largest
        /// that fits, or one that does not fit.
        fn index(&mut self) -> u64 {
            match self.below(8) {
                0 => TWO_32 - 1,
                1 => self.huge(),
                _ => self.below(6),
            }
        }
    }

    /// A matrix as the built-ins take it, and the columns of each row
    /// as a set of bits.
    struct Sample {
        rows: u64,
        cols: u64,
        offsets: Vec<u64>,
        columns: Vec<u64>,
        values: Vec<f32>,
        sets: Vec<u64>,
    }

    impl Sample {
        /// A valid matrix whose row `r` may hold the columns `allowed(r)`.
        fn new(gen: &mut Gen, rows: u64, cols: u64, allowed: impl Fn(usize) -> u64) -> Sample {
            let mut s = Sample {
                rows,
                cols,
                offsets: vec![0],
                columns: Vec::new(),
                values: Vec::new(),
                sets: Vec::new(),
            };
            for r in 0..rows as usize {
                let set = gen.below(1 << cols) & allowed(r);
                for c in (0..cols).filter(|c| set >> c & 1 == 1) {
                    s.columns.push(c);
                    s.values.push(gen.float());
                }
                s.offsets.push(s.columns.len() as u64);
                s.sets.push(set);
            }
            s
        }

        fn any(gen: &mut Gen) -> Sample {
            let (rows, cols) = (gen.below(5), gen.below(5));
            Sample::new(gen, rows, cols, |_| u64::MAX)
        }

        /// A mask for this matrix: cells that hold no entry.
        fn mask(&self, gen: &mut Gen) -> Sample {
            Sample::new(gen, self.rows, self.cols, |r| !self.sets[r])
        }

        /// Changes one thing, which most often makes the matrix wrong.
        fn spoil(&mut self, gen: &mut Gen) {
            let at = |gen: &mut Gen, len: usize| gen.below(len.max(1) as u64) as usize;
            match gen.below(8) {
                0 => self.rows = [gen.huge(), self.rows + 1][gen.below(2) as usize],
                1 => self.cols = [gen.huge(), self.cols / 2][gen.below(2) as usize],
                2 => {
                    let i = at(gen, self.offsets.len());
                    self.offsets[i] = gen.index();
                }
                3 if !self.columns.is_empty() => {
                    let i = at(gen, self.columns.len());
                    self.columns[i] = gen.index();
                }
                4 => {
                    self.values.pop();
                }
                5 => self.values.push(1.0),
                6 => {
                    self.offsets.pop();
                }
                _ => self.offsets.push(self.columns.len() as u64),
            }
        }

        fn args(&self) -> Vec<Value> {
            mat(
                self.rows,
                self.cols,
                &self.offsets,
                &self.columns,
                &self.values,
            )
        }

        fn pattern(&self) -> Vec<Value> {
            vec![list(&self.offsets), list(&self.columns)]
        }
    }

    const ALL: [Prim; 11] = [
        Prim::Csr,
        Prim::SparseIdentity,
        Prim::SparseDense,
        Prim::Spmm,
        Prim::Spgemm,
        Prim::Masked,
        Prim::ObservedCounts,
        Prim::FilterColumns,
        Prim::ColumnMeans,
        Prim::SparseColumnMeans,
        Prim::KnnGraph,
    ];

    /// The arguments of one round and, with `right`, what a result that
    /// is a vector must count, or `None` if the result is not checked
    /// that way.
    fn round(gen: &mut Gen, prim: Prim, right: bool) -> (Vec<Value>, Option<u64>) {
        let mut a = Sample::any(gen);
        let mut mask = a.mask(gen);
        if !right {
            if gen.below(4) == 0 {
                mask.spoil(gen);
            } else {
                a.spoil(gen);
            }
        }
        let masked = || with(a.args(), mask.pattern());
        match prim {
            Prim::Csr | Prim::SparseColumnMeans => (a.args(), None),
            Prim::SparseDense => (a.args(), Some(a.rows.wrapping_mul(a.cols))),
            Prim::SparseIdentity => {
                let n = if right { gen.below(6) } else { gen.huge() };
                (vec![Value::Nat(n)], None)
            }
            Prim::Spmm => {
                let b_cols = gen.below(4);
                let wrong = if right { 0 } else { gen.below(3) };
                let len = (a.cols.min(8) * b_cols + wrong) as usize;
                let b = Value::agg((0..len).map(|_| Value::F32(gen.float())).collect());
                let b_cols = if !right && gen.below(8) == 0 {
                    gen.huge()
                } else {
                    b_cols
                };
                (
                    with(a.args(), vec![b, Value::Nat(b_cols)]),
                    Some(a.rows.wrapping_mul(b_cols)),
                )
            }
            Prim::Spgemm => {
                let (rows, cols) = (a.cols.min(8) + u64::from(!right), gen.below(5));
                let b = Sample::new(gen, rows, cols, |_| u64::MAX);
                (with(a.args(), b.args()), None)
            }
            Prim::Masked | Prim::ColumnMeans => (masked(), None),
            Prim::ObservedCounts => (masked(), Some(a.cols)),
            Prim::FilterColumns => {
                let least = [gen.below(5), gen.huge()][usize::from(gen.below(16) == 0)];
                (with(masked(), vec![Value::Nat(least)]), None)
            }
            _ => knn_round(gen, right),
        }
    }

    fn knn_round(gen: &mut Gen, right: bool) -> (Vec<Value>, Option<u64>) {
        let (n, dim) = (2 + gen.below(5), 1 + gen.below(3));
        let k = 1 + gen.below(n - 1);
        let mut points: Vec<f32> = (0..n * dim).map(|_| gen.small()).collect();
        let mut sizes = [n, dim, k];
        if !right {
            match gen.below(4) {
                0 => {
                    let i = gen.below(points.len() as u64) as usize;
                    points[i] = gen.float();
                }
                1 => {
                    points.pop();
                }
                _ => {
                    let i = gen.below(3) as usize;
                    sizes[i] = [0, n, gen.huge()][gen.below(3) as usize];
                }
            }
        }
        let mut args = vec![vector(&points)];
        args.extend(sizes.map(Value::Nat));
        (args, None)
    }

    /// With `Ok (offsets, columns, entries)` of a result: that `csr`
    /// takes the three as a matrix of `rows` by `cols`.
    fn is_a_matrix(rows: u64, cols: u64, three: &[Value]) -> bool {
        let mut args = vec![Value::Nat(rows), Value::Nat(cols)];
        args.extend(three.iter().cloned());
        outcome(&run(Prim::Csr, &args)).is_ok()
    }

    fn nat(v: &Value) -> u64 {
        size(v).unwrap_or(u64::MAX)
    }

    /// Whether a result that was accepted is one the built-in may give
    /// for these arguments.
    fn sound(prim: Prim, args: &[Value], got: &Value) -> bool {
        match prim {
            Prim::SparseIdentity => {
                let n = nat(&args[0]);
                is_a_matrix(n, n, items(got))
            }
            Prim::Spgemm => is_a_matrix(nat(&args[0]), nat(&args[6]), items(got)),
            Prim::KnnGraph => {
                let (n, k) = (nat(&args[1]), nat(&args[3]));
                let three = items(got);
                is_a_matrix(n, n, three) && items(&three[2]).len() as u64 == n * k
            }
            Prim::FilterColumns => {
                let six = items(got);
                let (rows, kept) = (nat(&args[0]), items(&six[0]).len() as u64);
                let mut mask = six[4..].to_vec();
                mask.push(vector(&vec![0.0; items(&six[5]).len()]));
                is_a_matrix(rows, kept, &six[1..4]) && is_a_matrix(rows, kept, &mask)
            }
            _ => true,
        }
    }

    /// The audit of the sparse functions (R10): 1,000,000 calls, half
    /// of them with arguments that are a matrix and what the built-in
    /// needs with it, half with one thing changed. No call panics and
    /// none faults. With right arguments no built-in refuses, but for a
    /// column that has no observed cell or a distance past f32; and a
    /// result that is a matrix is one that `csr` takes.
    #[test]
    fn one_million_inputs_and_no_sparse_function_panics() {
        let mut gen = Gen(0x9E37_79B9_7F4A_7C15);
        let mut accepted = 0_u32;
        for i in 0..1_000_000_u64 {
            let prim = ALL[(i % 11) as usize];
            let right = gen.below(2) == 0;
            let (args, count) = round(&mut gen, prim, right);
            let result = run(prim, &args);
            let got = match outcome(&result) {
                Ok(got) => got,
                Err(index) => {
                    let allowed = match prim {
                        Prim::ColumnMeans | Prim::SparseColumnMeans => index == COLUMN_MISSING,
                        Prim::KnnGraph => index == DISTANCE_OVERFLOW,
                        _ => false,
                    };
                    assert!(!right || allowed, "round {i}: refused with {index}");
                    continue;
                }
            };
            accepted += 1;
            if let Some(count) = count {
                assert_eq!(items(got).len() as u64, count, "round {i}");
            }
            assert!(sound(prim, &args, got), "round {i}");
        }
        assert!(accepted > 450_000, "{accepted}");
    }
}
