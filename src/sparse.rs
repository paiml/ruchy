//! The sparse built-ins of the prelude: aprender's CSR matrix.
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

use super::*;
use crate::vm::Fault;

/// Runs the built-in `prim` if it is one of the sparse functions.
/// `args` has as many values as the built-in takes.
pub(super) fn run(prim: Prim, args: &[Value]) -> Result<Option<Value>, Fault> {
    let v = |k: usize| floats(&args[k]);
    let n = |k: usize| size(&args[k]);
    // Offsets or columns.
    let at = |k: usize| {
        let none = "a sparse built-in given indices that are not a vector";
        list(&args[k], none, NO_SIZE)
    };
    // The kernel with the matrix the arguments start with, and with more.
    // `ColumnMissing` comes with the column.
    macro_rules! of_matrix {
        ($kernel:ident $(, $more:expr)*) => {
            answer($kernel(n(0)?, n(1)?, &at(2)?, &at(3)?, &v(4)? $(, $more)*), &[6])
        };
    }
    match prim {
        Prim::Csr => of_matrix!(csr_f32),
        // `NotFinite` and `DistanceOverflow` come with an index.
        Prim::KnnGraph => answer(knn_graph_f32(&v(0)?, n(1)?, n(2)?, n(3)?), &[4, 5]),
        Prim::SparseIdentity => answer(sparse_identity_f32(n(0)?), &[]),
        Prim::SparseDense => of_matrix!(sparse_dense_f32),
        Prim::SparseColumnMeans => of_matrix!(sparse_column_means_f32),
        Prim::Spmm => of_matrix!(spmm_f32, &v(5)?, n(6)?),
        Prim::Spgemm => of_matrix!(spgemm_f32, n(5)?, n(6)?, &at(7)?, &at(8)?, &v(9)?),
        Prim::Masked => of_matrix!(masked_f32, &at(5)?, &at(6)?),
        Prim::ObservedCounts => of_matrix!(observed_counts_f32, &at(5)?, &at(6)?),
        Prim::ColumnMeans => of_matrix!(column_means_f32, &at(5)?, &at(6)?),
        Prim::FilterColumns => of_matrix!(filter_columns_f32, &at(5)?, &at(6)?, n(7)?),
        _ => return Ok(None),
    }
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::equal;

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

    fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
        super::run(prim, args).transpose()
    }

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
            let Value::Variant(index, _) = &fields[0] else {
                panic!("not an error");
            };
            return Err(*index);
        }
        Ok(&fields[0])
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
