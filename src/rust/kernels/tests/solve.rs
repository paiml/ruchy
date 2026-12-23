//! The dense solvers.

use super::*;

/// `g * gᵀ + shift` for a random `g`: positive definite, or close to it.
/// Sometimes one element is another number.
fn definite(gen: &mut Gen, n: usize) -> Vec<f64> {
    let g: Vec<f64> = (0..n * n).map(|_| gen.number()).collect();
    let shift = [0.0, 0.1, 1.0][gen.below(3) as usize];
    let mut a = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..n {
            a[i * n + j] = (0..n).map(|k| g[i * n + k] * g[j * n + k]).sum::<f64>();
        }
        a[i * n + i] += shift;
    }
    if n > 0 && gen.one_in(4) {
        a[gen.below((n * n) as u64) as usize] = gen.hard();
    }
    a
}

fn single(xs: &[f64]) -> Vec<f32> {
    xs.iter().map(|x| *x as f32).collect()
}

#[test]
fn cholesky() {
    let (mut gen, mut seen) = (Gen(1), [(); 4].map(|()| Seen::default()));
    for _ in 0..4_000 {
        let side = gen.below(8) as usize;
        let n = gen.near(side as u64);
        let a = definite(&mut gen, side);
        let given = cholesky_f64(&a, n);
        // What it gives, or any matrix: a diagonal of 0 is no error here.
        let l = match &given {
            Ok(Ok(l)) if gen.one_in(2) => l.to_vec(),
            _ => gen.numbers(side * side),
        };
        seen[0].add(same(Prim::Cholesky, &[f64s(&a), Value::Nat(n)], given));
        let len = gen.near(side as u64).min(20) as usize;
        let b = gen.numbers(len);
        let args = [f64s(&l), Value::Nat(n), f64s(&b)];
        seen[1].add(same(
            Prim::CholeskySolve,
            &args,
            cholesky_solve_f64(&l, &b, n),
        ));

        let (a, l, b) = (single(&a), single(&l), single(&b));
        let args = [f32s(&a), Value::Nat(n)];
        seen[2].add(same(Prim::CholeskyF32, &args, cholesky_f32(&a, n)));
        let args = [f32s(&l), Value::Nat(n), f32s(&b)];
        seen[3].add(same(
            Prim::CholeskySolveF32,
            &args,
            cholesky_solve_f32(&l, &b, n),
        ));
    }
    seen[0].all("cholesky", &[0, 1]);
    seen[1].all("cholesky_solve", &[0, 2]);
    seen[2].all("cholesky_f32", &[0, 1]);
    seen[3].all("cholesky_solve_f32", &[0, 2]);
}

#[test]
fn lu() {
    let (mut gen, mut seen) = (Gen(2), [(); 4].map(|()| Seen::default()));
    for _ in 0..3_000 {
        let side = gen.below(7) as usize;
        let n = gen.near(side as u64);
        let mut a = gen.floats(side * side);
        if side > 1 && gen.one_in(6) {
            // Two rows alike, up to a little.
            a.copy_within(..side, side);
            a[side] += [0.0, 1e-5, 1e-3][gen.below(3) as usize];
        }
        let len = gen.near(side as u64).min(20) as usize;
        let b = gen.floats(len);
        let args = [f32s(&a), Value::Nat(n), f32s(&b)];
        seen[0].add(same(Prim::LuSolve, &args, lu_solve_f32(&a, &b, n)));
        let args = &args[..2];
        seen[1].add(same(Prim::LuL, args, lu_l_f32(&a, n)));
        seen[2].add(same(Prim::LuU, args, lu_u_f32(&a, n)));
        seen[3].add(same(Prim::LuP, args, lu_p_f32(&a, n)));
    }
    seen[0].all("lu_solve", &[0, 2, 3]);
    seen[1].all("lu_l", &[0, 3]);
    seen[2].all("lu_u", &[0, 3]);
    seen[3].all("lu_p", &[0, 3]);
}

#[test]
fn qr() {
    let (mut gen, mut seen) = (Gen(3), [(); 3].map(|()| Seen::default()));
    for _ in 0..3_000 {
        let cols = gen.below(6) as usize;
        let rows = cols + gen.below(4) as usize;
        let mut a = gen.floats(rows * cols);
        if cols > 0 && gen.one_in(6) {
            // A column of zeros, or nearly.
            let (at, x) = (
                gen.below(cols as u64) as usize,
                [0.0, 1e-8, 1e-7][gen.below(3) as usize],
            );
            a.iter_mut().skip(at).step_by(cols).for_each(|v| *v = x);
        }
        let (m, n) = (gen.near(rows as u64), gen.near(cols as u64));
        let args = [f32s(&a), Value::Nat(m), Value::Nat(n)];
        seen[0].add(same(Prim::QrR, &args, qr_r_f32(&a, m, n)));
        seen[1].add(same(Prim::QrQ, &args, qr_q_f32(&a, m, n)));
        let len = gen.near(rows as u64).min(20) as usize;
        let b = gen.floats(len);
        let [a_, m_, n_] = args;
        let args = [a_, m_, n_, f32s(&b)];
        seen[2].add(same(Prim::QrSolve, &args, qr_solve_f32(&a, m, n, &b)));
    }
    // `q` is square, however few columns there are.
    let far = u64::from(u32::MAX);
    let args = [f32s(&[]), Value::Nat(far), Value::Nat(0)];
    seen[1].add(same(Prim::QrQ, &args, qr_q_f32(&[], far, 0)));
    seen[0].all("qr_r", &[2, 4]);
    seen[1].all("qr_q", &[2, 4, u32::MAX]);
    seen[2].all("qr_solve", &[2, 3, 4]);
}

/// The sizes of a small matrix.
fn sizes(gen: &mut Gen) -> (usize, usize) {
    (gen.below(6) as usize, gen.below(6) as usize)
}

#[test]
fn products() {
    let (mut gen, mut seen) = (Gen(4), [(); 4].map(|()| Seen::default()));
    for _ in 0..3_000 {
        let (rows, cols) = sizes(&mut gen);
        let (n, k) = (gen.near(rows as u64), gen.near(cols as u64));
        let (alpha, beta) = match gen.one_in(4) {
            true => (gen.hard() as f32, gen.hard() as f32),
            false => (gen.number() as f32, gen.number() as f32),
        };
        let more = |gen: &mut Gen, len: usize| match gen.one_in(20) {
            true => gen.floats(len + 1),
            false => gen.floats(len),
        };
        let (a, b) = (more(&mut gen, rows * cols), more(&mut gen, rows * cols));
        let (s, c) = (more(&mut gen, rows * rows), more(&mut gen, rows * rows));
        let (nat, float) = (Value::Nat, Value::F32);
        let args = [
            f32s(&a),
            nat(n),
            nat(k),
            float(alpha),
            float(beta),
            f32s(&c),
        ];
        seen[0].add(same(Prim::Syrk, &args, syrk_f32(&a, n, k, alpha, beta, &c)));
        let args = [
            f32s(&a),
            f32s(&b),
            nat(n),
            nat(k),
            float(alpha),
            float(beta),
            f32s(&c),
        ];
        seen[1].add(same(
            Prim::Syr2k,
            &args,
            syr2k_f32(&a, &b, n, k, alpha, beta, &c),
        ));
        let args = [f32s(&s), nat(n), nat(k), float(alpha), f32s(&b)];
        seen[2].add(same(Prim::Trmm, &args, trmm_f32(&s, n, k, alpha, &b)));
        let args = [
            f32s(&s),
            f32s(&a),
            nat(n),
            nat(k),
            float(alpha),
            float(beta),
            f32s(&b),
        ];
        seen[3].add(same(
            Prim::Symm,
            &args,
            symm_f32(&s, &a, n, k, alpha, beta, &b),
        ));
    }
    for (what, seen) in ["syrk", "syr2k", "trmm", "symm"].iter().zip(&seen) {
        seen.all(what, &[2]);
    }
}

#[test]
fn triangles() {
    let (mut gen, mut seen) = (Gen(5), Seen::default());
    for _ in 0..4_000 {
        let (rows, cols) = sizes(&mut gen);
        let (n, nrhs) = (gen.near(rows as u64), gen.near(cols as u64));
        let mut a = gen.floats(rows * rows);
        if rows > 0 && gen.one_in(6) {
            a[gen.below(rows as u64) as usize * (rows + 1)] = 1e-7;
        }
        let b = gen.floats(rows * cols);
        let (upper, ones) = (gen.one_in(2), gen.one_in(2));
        let choice = |which: bool| crate::aprender::variant(u32::from(which), Vec::new());
        let args = [
            f32s(&a),
            Value::Nat(n),
            Value::Nat(nrhs),
            choice(upper),
            choice(!ones),
            f32s(&b),
        ];
        seen.add(same(
            Prim::Trsm,
            &args,
            trsm_f32(&a, n, nrhs, upper, ones, &b),
        ));
    }
    seen.all("trsm", &[2, 3]);
}
