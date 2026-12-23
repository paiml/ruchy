//! The sparse matrices.

use super::*;

/// A sparse matrix, or a mask when nobody asks for its values.
#[derive(Clone)]
struct Csr {
    rows: u64,
    cols: u64,
    off: Vec<u64>,
    col: Vec<u64>,
    val: Vec<f32>,
}

/// The matrix with a value in each cell that `takes` says.
fn csr(gen: &mut Gen, rows: u64, cols: u64, mut takes: impl FnMut(u64, u64) -> bool) -> Csr {
    let (mut off, mut col) = (vec![0], Vec::new());
    for i in 0..rows {
        col.extend((0..cols).filter(|j| takes(i, *j)));
        off.push(col.len() as u64);
    }
    let val = gen.floats(col.len());
    Csr {
        rows,
        cols,
        off,
        col,
        val,
    }
}

/// The matrix with one thing wrong, if there is something to change.
fn damaged(gen: &mut Gen, mut m: Csr) -> Csr {
    let far = [gen.far(), 1 << 32, u64::from(u32::MAX)][gen.below(3) as usize];
    let some = |gen: &mut Gen, len: usize| gen.below(len.max(1) as u64) as usize;
    let (o, c) = (some(gen, m.off.len()), some(gen, m.col.len()));
    let entry = !m.col.is_empty();
    match gen.below(11) {
        0 => m.rows = gen.near(m.rows + 1),
        1 => m.cols = m.cols.saturating_sub(1),
        2 => m.cols = far,
        3 => m.off[o] = far,
        4 => m.off[o] += 1,
        5 => drop(m.off.pop()),
        6 if entry => m.col[c] = far,
        7 if entry => m.col[c] = gen.below(m.cols),
        8 => m.val.push(1.0),
        9 if entry => drop(m.col.pop()),
        _ => m.rows = far,
    }
    m
}

fn sides(gen: &mut Gen) -> (u64, u64) {
    (gen.below(7), gen.below(7))
}

/// A small matrix, one in `n` times with something wrong.
fn matrix(gen: &mut Gen, rows: u64, cols: u64, n: u64) -> Csr {
    let share = 1 + gen.below(4);
    let mut dice = Gen(gen.next() | 1);
    let m = csr(gen, rows, cols, |_, _| dice.one_in(share));
    match gen.one_in(n) {
        true => damaged(gen, m),
        false => m,
    }
}

impl Csr {
    fn args(&self) -> Vec<Value> {
        vec![
            Value::Nat(self.rows),
            Value::Nat(self.cols),
            nats(&self.off),
            nats(&self.col),
            f32s(&self.val),
        ]
    }
}

/// `f` with the five arguments of the matrix `m`, then those given.
macro_rules! on {
    ($f:ident($m:expr $(, $more:expr)*)) => {
        $f($m.rows, $m.cols, &$m.off, &$m.col, &$m.val $(, $more)*)
    };
}

#[test]
fn one_matrix() {
    let (mut gen, mut seen) = (Gen(41), [(); 3].map(|()| Seen::default()));
    for _ in 0..6_000 {
        let (rows, cols) = sides(&mut gen);
        let m = matrix(&mut gen, rows, cols, 3);
        let args = m.args();
        seen[0].add(same(Prim::Csr, &args, on!(csr_f32(m))));
        // The interpreter has room for 2^32 cells that nobody wants to see.
        if m.rows.saturating_mul(m.cols) < 1 << 20 || m.rows.min(m.cols) >= 1 << 32 {
            seen[1].add(same(Prim::SparseDense, &args, on!(sparse_dense_f32(m))));
        }
        if m.cols < 1 << 20 {
            let given = on!(sparse_column_means_f32(m));
            seen[2].add(same(Prim::SparseColumnMeans, &args, given));
        }
    }
    seen[0].all("csr", &[0, 1, 2, 4]);
    seen[1].all("sparse_dense", &[0, 1, 2, 4]);
    seen[2].all("sparse_column_means", &[0, 1, 2, 4, 6]);
    for n in (0..40).chain([1 << 32, u64::MAX]) {
        let given = sparse_identity_f32(n);
        let outcome = same(Prim::SparseIdentity, &[Value::Nat(n)], given);
        assert_eq!(outcome, (n > 40).then_some(4), "{n}");
    }
}

#[test]
fn products() {
    let (mut gen, mut seen) = (Gen(42), [(); 2].map(|()| Seen::default()));
    for _ in 0..6_000 {
        let ((rows, inner), (width, _)) = (sides(&mut gen), sides(&mut gen));
        let a = matrix(&mut gen, rows, inner, 6);
        let b = gen.floats((inner * width) as usize);
        let width = gen.near(width);
        let mut args = a.args();
        args.extend([f32s(&b), Value::Nat(width)]);
        // With no columns inside, a row may be as wide as one likes.
        if a.rows.saturating_mul(width) < 1 << 20 || a.cols > 0 {
            let given = on!(spmm_f32(a, &b, width));
            seen[0].add(same(Prim::Spmm, &args, given));
        }
        let other = if gen.one_in(12) { inner + 1 } else { inner };
        let cols = sides(&mut gen).0;
        let b = matrix(&mut gen, other, cols, 6);
        if b.cols < 1 << 20 {
            let mut args = a.args();
            args.extend(b.args());
            let given = on!(spgemm_f32(a, b.rows, b.cols, &b.off, &b.col, &b.val));
            seen[1].add(same(Prim::Spgemm, &args, given));
        }
    }
    seen[0].all("spmm", &[0, 1, 2, 3, 4]);
    seen[1].all("spgemm", &[0, 1, 2, 3, 4]);
}

/// Sums that come to 0 in a product, and a row past any memory.
#[test]
fn edges() {
    let a = Csr {
        rows: 1,
        cols: 2,
        off: vec![0, 2],
        col: vec![0, 1],
        val: vec![1.0, -1.0],
    };
    let b = Csr {
        rows: 2,
        cols: 3,
        off: vec![0, 2, 4],
        col: vec![0, 2, 0, 2],
        val: vec![5.0, 1.0, 5.0, 2.0],
    };
    let mut args = a.args();
    args.extend(b.args());
    let given = on!(spgemm_f32(a, b.rows, b.cols, &b.off, &b.col, &b.val));
    let (_, col, val) = given.clone().expect("room").expect("shapes that fit");
    assert_eq!((&**col, &**val), (&[2][..], &[-1.0][..]));
    assert_eq!(same(Prim::Spgemm, &args, given), None);
    let far = (1u64 << 32) - 1;
    let none = Csr {
        rows: 3,
        cols: 0,
        off: vec![0; 4],
        col: vec![],
        val: vec![],
    };
    for (rows, width, want) in [(3, 1 << 32, Some(3)), (0, far, None), (3, 5, None)] {
        let m = Csr {
            rows,
            off: vec![0; rows as usize + 1],
            ..none.clone()
        };
        let mut args = m.args();
        args.extend([f32s(&[]), Value::Nat(width)]);
        let given = on!(spmm_f32(m, &[], width));
        assert_eq!(same(Prim::Spmm, &args, given), want, "{rows} {width}");
    }
}

/// A mask of cells that `m` has no value in, one in five times with
/// something wrong.
fn mask(gen: &mut Gen, m: &Csr, rows: u64, cols: u64) -> Csr {
    let mut full = vec![false; (rows * cols) as usize];
    for i in 0..rows as usize {
        for k in m.off[i]..m.off[i + 1] {
            full[i * cols as usize + m.col[k as usize] as usize] = true;
        }
    }
    let (share, one_shared) = (1 + gen.below(4), gen.one_in(10));
    let mut dice = Gen(gen.next() | 1);
    let mask = csr(gen, rows, cols, |i, j| {
        let shared = one_shared && dice.one_in(4);
        dice.one_in(share) && (shared || !full[(i * cols + j) as usize])
    });
    match gen.one_in(5) {
        true => damaged(gen, mask),
        false => mask,
    }
}

#[test]
fn masks() {
    let (mut gen, mut seen) = (Gen(43), [(); 4].map(|()| Seen::default()));
    for _ in 0..8_000 {
        let (rows, cols) = sides(&mut gen);
        let whole = matrix(&mut gen, rows, cols, u64::MAX);
        let mask = mask(&mut gen, &whole, rows, cols);
        let m = match gen.one_in(6) {
            true => damaged(&mut gen, whole),
            false => whole,
        };
        if m.cols >= 1 << 20 && m.cols < 1 << 32 {
            continue;
        }
        let mut args = m.args();
        args.extend([nats(&mask.off), nats(&mask.col)]);
        let given = on!(masked_f32(m, &mask.off, &mask.col));
        seen[0].add(same(Prim::Masked, &args, given));
        let given = on!(observed_counts_f32(m, &mask.off, &mask.col));
        seen[1].add(same(Prim::ObservedCounts, &args, given));
        let given = on!(column_means_f32(m, &mask.off, &mask.col));
        seen[2].add(same(Prim::ColumnMeans, &args, given));
        let min = if gen.one_in(20) {
            gen.far()
        } else {
            gen.below(rows + 2)
        };
        args.push(Value::Nat(min));
        let given = on!(filter_columns_f32(m, &mask.off, &mask.col, min));
        seen[3].add(same(Prim::FilterColumns, &args, given));
    }
    seen[0].all("masked", &[0, 1, 2, 4, 5]);
    seen[1].all("observed_counts", &[0, 1, 2, 4, 5]);
    seen[2].all("column_means", &[0, 1, 2, 4, 5, 6]);
    seen[3].all("filter_columns", &[0, 1, 2, 4, 5]);
}

#[test]
fn neighbours() {
    let (mut gen, mut seen) = (Gen(44), Seen::default());
    for _ in 0..6_000 {
        let (n, dims) = (gen.below(14), gen.below(4));
        // Few different numbers, so that many points are equally near.
        let points: Vec<f32> = match gen.one_in(3) {
            true => (0..n * dims).map(|_| gen.below(3) as f32).collect(),
            false => gen.floats((n * dims) as usize),
        };
        let (n, dims, k) = (gen.near(n), gen.near(dims), gen.near(n / 2));
        let args = [
            f32s(&points),
            Value::Nat(n),
            Value::Nat(dims),
            Value::Nat(k),
        ];
        seen.add(same(
            Prim::KnnGraph,
            &args,
            knn_graph_f32(&points, n, dims, k),
        ));
    }
    let far = [Value::Nat(1 << 17), Value::Nat(1), Value::Nat(1 << 15)];
    let points = vec![0.0f32; 1 << 17];
    let given = knn_graph_f32(&points, 1 << 17, 1, 1 << 15);
    let [n, dims, k] = far;
    seen.add(same(Prim::KnnGraph, &[f32s(&points), n, dims, k], given));
    seen.all("knn_graph", &[0, 1, 2, 3, 4, 5, 6]);
}
