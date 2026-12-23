// The tensors of aprender-tensor 0.82.0 (see `../kernels.rs`).

/// A tensor as a program holds it: its shape and its elements.
type Tensor = (Rc<Vec<u64>>, Floats);

/// How many elements a tensor of this `shape` has, if that can be counted.
fn elements(shape: &[u64]) -> Option<u64> {
    if shape.contains(&0) {
        return Some(0);
    }
    shape.iter().try_fold(1u64, |all, n| all.checked_mul(*n))
}

/// Whether a tensor of this `shape` has `len` elements.
fn fits(shape: &[u64], len: usize) -> bool {
    shape.iter().all(|n| *n < 1 << 32) && elements(shape) == Some(len as u64)
}

/// The elements of a tensor, if its `shape` has as many.
fn tensor_f32(shape: &[u64], data: &[f32]) -> Result<Result<Floats, u32>, Fault> {
    if !fits(shape, data.len()) {
        return Ok(Err(0));
    }
    Ok(Ok(Rc::new(own(data)?)))
}

/// The elements of a tensor under another shape.
fn reshape_f32(shape: &[u64], data: &[f32], new: &[u64]) -> Result<Result<Floats, u32>, Fault> {
    if fits(shape, data.len()) && !fits(new, data.len()) {
        return Ok(Err(1));
    }
    tensor_f32(shape, data)
}

/// The sum of the diagonal of a square matrix.
fn trace_f32(shape: &[u64], a: &[f32]) -> Result<Result<f32, u32>, Fault> {
    if !fits(shape, a.len()) {
        return Ok(Err(0));
    }
    let &[n, m] = shape else {
        return Ok(Err(2));
    };
    if n != m {
        return Ok(Err(2));
    }
    let mut sum = 0.0f32;
    for i in 0..n as usize {
        sum += a[i * n as usize + i];
    }
    Ok(Ok(sum))
}

/// The labels of both inputs and of the result in `spec`.
fn labels(spec: &str) -> Option<[&[u8]; 3]> {
    let (inputs, out) = spec.split_once("->")?;
    let (a, b) = inputs.split_once(',')?;
    let all = [a.as_bytes(), b.as_bytes(), out.as_bytes()];
    let letters = all.iter().all(|x| x.iter().all(u8::is_ascii_lowercase));
    let once = (1..out.len()).all(|i| !all[2][..i].contains(&all[2][i]));
    (letters && once).then_some(all)
}

/// Notes the length of each label that names an axis of `shape`.
fn measure(labels: &[u8], shape: &[u64], sizes: &mut [Option<u64>; 256]) -> Result<(), u32> {
    if labels.len() != shape.len() {
        return Err(2);
    }
    for (label, n) in labels.iter().zip(shape) {
        if *sizes[usize::from(*label)].get_or_insert(*n) != *n {
            return Err(3);
        }
    }
    Ok(())
}

/// How far apart two elements are whose index for `label` differs by one.
fn stride(labels: &[u8], shape: &[u64], label: u8) -> usize {
    let (mut below, mut sum) = (1usize, 0usize);
    for (l, n) in labels.iter().zip(shape).rev() {
        if *l == label {
            sum = sum.wrapping_add(below);
        }
        // Past the range only if another axis has length 0.
        below = below.wrapping_mul(*n as usize);
    }
    sum
}

/// Adds `a * b` to `out` for each choice of an index per loop. A loop is
/// its length and its strides in `out`, `a` and `b`.
fn walk(loops: &[(usize, [usize; 3])], at: [usize; 3], out: &mut [f32], a: &[f32], b: &[f32]) {
    match loops {
        [] => out[at[0]] += a[at[1]] * b[at[2]],
        [(n, [1, 0, 1])] => {
            let x = a[at[1]];
            for (o, y) in out[at[0]..][..*n].iter_mut().zip(&b[at[2]..][..*n]) {
                *o += x * y;
            }
        }
        [(n, step), inner @ ..] => {
            for i in 0..*n {
                let at = [
                    at[0] + i * step[0],
                    at[1] + i * step[1],
                    at[2] + i * step[2],
                ];
                walk(inner, at, out, a, b);
            }
        }
    }
}

/// The product of two tensors, summed over the labels that `spec` leaves
/// out of the result.
fn einsum_f32(
    spec: &str,
    sa: &[u64],
    a: &[f32],
    sb: &[u64],
    b: &[f32],
) -> Result<Result<Tensor, u32>, Fault> {
    if !fits(sa, a.len()) || !fits(sb, b.len()) {
        return Ok(Err(0));
    }
    let Some([la, lb, lo]) = labels(spec) else {
        return Ok(Err(2));
    };
    let mut sizes = [None; 256];
    if let Err(e) = measure(la, sa, &mut sizes).and_then(|()| measure(lb, sb, &mut sizes)) {
        return Ok(Err(e));
    }
    let mut summed: Vec<u8> = Vec::new();
    for l in la.iter().chain(lb) {
        if !lo.contains(l) && !summed.contains(l) {
            summed.push(*l);
        }
    }
    let both = summed.iter().all(|l| la.contains(l) && lb.contains(l));
    if !both || lo.iter().any(|l| sizes[usize::from(*l)].is_none()) {
        return Ok(Err(2));
    }
    let size = |l: &u8| sizes[usize::from(*l)].unwrap_or(0);
    let shape: Vec<u64> = lo.iter().map(size).collect();
    // An element adds its products in the order of the summed labels. That
    // leaves the last label of the result free to be the inner loop.
    let (last, first) = lo
        .split_last()
        .map_or((&[][..], lo), |(l, first)| (std::slice::from_ref(l), first));
    let order = || first.iter().chain(&summed).chain(last);
    let all: Vec<u64> = order().map(size).collect();
    let (Some(count), Some(steps)) = (elements(&shape), elements(&all)) else {
        return Err(Fault::Memory);
    };
    let mut out = blank(usize::try_from(count).map_err(|_| Fault::Memory)?, 0.0f32)?;
    if steps > 0 {
        let each = |l: &u8| {
            (
                size(l) as usize,
                [
                    stride(lo, &shape, *l),
                    stride(la, sa, *l),
                    stride(lb, sb, *l),
                ],
            )
        };
        let loops: Vec<(usize, [usize; 3])> = order().map(each).collect();
        walk(&loops, [0; 3], &mut out, a, b);
    }
    Ok(Ok((Rc::new(shape), Rc::new(out))))
}

/// The product of two matrices.
fn matmul_f32(sa: &[u64], a: &[f32], sb: &[u64], b: &[f32]) -> Result<Result<Tensor, u32>, Fault> {
    einsum_f32("ij,jk->ik", sa, a, sb, b)
}

/// The products of as many pairs of matrices as the first axis has.
fn batch_matmul_f32(
    sa: &[u64],
    a: &[f32],
    sb: &[u64],
    b: &[f32],
) -> Result<Result<Tensor, u32>, Fault> {
    einsum_f32("bij,bjk->bik", sa, a, sb, b)
}

/// The product of each element of one vector with each of another.
fn outer_f32(sa: &[u64], a: &[f32], sb: &[u64], b: &[f32]) -> Result<Result<Tensor, u32>, Fault> {
    einsum_f32("i,j->ij", sa, a, sb, b)
}
