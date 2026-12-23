// The transforms of aprender-fft 0.82.0 (see `../kernels.rs`).

/// A complex number: its real and its imaginary part.
type C32 = (f32, f32);

/// `(cos, sin)` of `2π · num / den`, reduced to an eighth of a turn in whole
/// numbers.
fn turn(num: u128, den: u128) -> (f64, f64) {
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_4};
    let eighths = 8 * (num % den);
    let (octant, rest) = (eighths / den, eighths % den);
    let odd = octant % 2 == 1;
    let (c, s) = if odd && rest == 0 {
        (FRAC_1_SQRT_2, FRAC_1_SQRT_2)
    } else {
        // An odd eighth is measured back from its far end.
        let part = if odd { den - rest } else { rest };
        let x = FRAC_PI_4 * (part as f64 / den as f64);
        (cos_small(x), sin_small(x))
    };
    let (cos, sin) = match octant {
        0 => (c, s),
        1 => (s, c),
        2 => (-s, c),
        3 => (-c, s),
        4 => (-c, -s),
        5 => (-s, -c),
        6 => (s, -c),
        _ => (c, -s),
    };
    // Adding zero turns a negative zero into zero.
    (cos + 0.0, sin + 0.0)
}

/// `sin x` for `0 <= x <= π/4`, by its Taylor series to `x^17`.
fn sin_small(x: f64) -> f64 {
    const S: [f64; 8] = [
        -1.0 / 6.0,
        1.0 / 120.0,
        -1.0 / 5040.0,
        1.0 / 362_880.0,
        -1.0 / 39_916_800.0,
        1.0 / 6_227_020_800.0,
        -1.0 / 1_307_674_368_000.0,
        1.0 / 355_687_428_096_000.0,
    ];
    let x2 = x * x;
    let mut sum = 0.0;
    for k in S.iter().rev() {
        sum = (sum + k) * x2;
    }
    x + x * sum
}

/// `cos x` for `0 <= x <= π/4`, by its Taylor series to `x^18`.
fn cos_small(x: f64) -> f64 {
    const C: [f64; 9] = [
        -1.0 / 2.0,
        1.0 / 24.0,
        -1.0 / 720.0,
        1.0 / 40_320.0,
        -1.0 / 3_628_800.0,
        1.0 / 479_001_600.0,
        -1.0 / 87_178_291_200.0,
        1.0 / 20_922_789_888_000.0,
        -1.0 / 6_402_373_705_728_000.0,
    ];
    let x2 = x * x;
    let mut sum = 0.0;
    for k in C.iter().rev() {
        sum = (sum + k) * x2;
    }
    1.0 + sum
}

/// The product of two complex numbers.
fn times(a: C32, b: C32) -> C32 {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

/// The complex numbers with the parts `re` and `im`, if there are as many
/// of each.
fn pairs(re: &[f32], im: &[f32]) -> Result<Option<Vec<C32>>, Fault> {
    if re.len() != im.len() {
        return Ok(None);
    }
    let mut out = room(re.len())?;
    out.extend(re.iter().copied().zip(im.iter().copied()));
    Ok(Some(out))
}

/// One part of each number of `xs`.
fn part(xs: &[C32], of: fn(&C32) -> f32) -> Result<Floats, Fault> {
    let mut out = room(xs.len())?;
    out.extend(xs.iter().map(of));
    Ok(Rc::new(out))
}

/// The result `xs`, as its two parts.
fn parts(xs: &[C32]) -> Given<(Floats, Floats)> {
    Ok(Ok((part(xs, |x| x.0)?, part(xs, |x| x.1)?)))
}

/// Why no vector of length `n` can be transformed.
fn no_power(n: u64) -> Option<(u32, u64)> {
    match n {
        0 => Some((0, 0)),
        _ if !n.is_power_of_two() => Some((1, n)),
        _ => None,
    }
}

/// Why no grid of `len` entries with these `sizes` can be transformed.
fn no_grid(len: usize, sizes: &[u64]) -> Option<(u32, u64)> {
    if sizes.contains(&0) {
        return Some((0, 0));
    }
    let all = sizes.iter().try_fold(1u64, |all, n| all.checked_mul(*n));
    if all != Some(len as u64) {
        return Some((2, 0));
    }
    sizes.iter().find_map(|n| no_power(*n))
}

/// `exp(-2πi · k / n)` for each `k` below `n / 2`.
fn twiddles(n: usize) -> Result<Vec<C32>, Fault> {
    let mut out = room(n / 2)?;
    for k in 0..n / 2 {
        let (cos, sin) = turn(k as u128, n as u128);
        out.push((cos as f32, (0.0 - sin) as f32));
    }
    Ok(out)
}

/// Transforms `x`, whose length is a power of two; `w` are its `twiddles`.
/// The inverse also divides by the length.
fn transform(x: &mut [C32], w: &[C32], inverse: bool) {
    let n = x.len();
    for i in 1..n {
        let j = i.reverse_bits() >> (n.leading_zeros() + 1);
        if i < j {
            x.swap(i, j);
        }
    }
    let sign = if inverse { -1.0f32 } else { 1.0 };
    let mut half = 1;
    while half < n {
        let step = n / (2 * half);
        for group in x.chunks_exact_mut(2 * half) {
            let (evens, odds) = group.split_at_mut(half);
            for ((even, odd), w) in evens.iter_mut().zip(odds).zip(w.iter().step_by(step)) {
                let t = times((w.0, sign * w.1), *odd);
                *odd = (even.0 - t.0, even.1 - t.1);
                *even = (even.0 + t.0, even.1 + t.1);
            }
        }
        half *= 2;
    }
    if inverse {
        let scale = 1.0 / n as f32;
        for x in x {
            *x = (x.0 * scale, x.1 * scale);
        }
    }
}

/// Transforms `x` along an axis of `n` entries that are `stride` apart.
fn along(x: &mut [C32], n: usize, stride: usize, inverse: bool) -> Result<(), Fault> {
    let w = twiddles(n)?;
    if stride == 1 {
        x.chunks_exact_mut(n)
            .for_each(|line| transform(line, &w, inverse));
        return Ok(());
    }
    let mut line = blank(n, (0.0f32, 0.0f32))?;
    for block in x.chunks_exact_mut(n * stride) {
        for at in 0..stride {
            for (l, x) in line.iter_mut().zip(block[at..].iter().step_by(stride)) {
                *l = *x;
            }
            transform(&mut line, &w, inverse);
            for (l, x) in line.iter().zip(block[at..].iter_mut().step_by(stride)) {
                *x = *l;
            }
        }
    }
    Ok(())
}

/// The transform, or its inverse, of `count` vectors of length `n`, laid
/// end to end.
fn fft_batched_f32(
    re: &[f32],
    im: &[f32],
    n: u64,
    count: u64,
    inverse: bool,
) -> Given<(Floats, Floats)> {
    let Some(mut x) = pairs(re, im)? else {
        return Ok(Err((2, 0)));
    };
    if let Some(e) = no_power(n) {
        return Ok(Err(e));
    }
    if n.checked_mul(count) != Some(x.len() as u64) {
        return Ok(Err((2, 0)));
    }
    // Without a vector nothing bounds `n`.
    if count > 0 {
        along(&mut x, n as usize, 1, inverse)?;
    }
    parts(&x)
}

/// The transform, or its inverse, of a vector whose length is a power of
/// two.
fn fft_f32(re: &[f32], im: &[f32], inverse: bool) -> Given<(Floats, Floats)> {
    if re.len() != im.len() {
        return Ok(Err((2, 0)));
    }
    fft_batched_f32(re, im, re.len() as u64, 1, inverse)
}

/// The first `n / 2 + 1` entries of the transform of `n` real numbers.
fn rfft_f32(re: &[f32]) -> Given<(Floats, Floats)> {
    if let Some(e) = no_power(re.len() as u64) {
        return Ok(Err(e));
    }
    let mut x = room(re.len())?;
    x.extend(re.iter().map(|x| (*x, 0.0f32)));
    along(&mut x, re.len(), 1, false)?;
    parts(&x[..re.len() / 2 + 1])
}

/// The `n` real numbers whose transform starts with the entries given.
fn irfft_f32(re: &[f32], im: &[f32], n: u64) -> Given<Floats> {
    let Some(half) = pairs(re, im)? else {
        return Ok(Err((2, 0)));
    };
    if let Some(e) = no_power(n) {
        return Ok(Err(e));
    }
    if n / 2 + 1 != half.len() as u64 {
        return Ok(Err((2, 0)));
    }
    let n = n as usize;
    let mut x = blank(n, (0.0f32, 0.0f32))?;
    x[..half.len()].copy_from_slice(&half);
    for k in 1..n / 2 {
        x[n - k] = (half[k].0, -half[k].1);
    }
    along(&mut x, n, 1, true)?;
    Ok(Ok(part(&x, |x| x.0)?))
}

/// The transform of a grid of `ny` rows with `nx` entries.
fn fft2_f32(re: &[f32], im: &[f32], nx: u64, ny: u64) -> Given<(Floats, Floats)> {
    let Some(mut x) = pairs(re, im)? else {
        return Ok(Err((2, 0)));
    };
    if let Some(e) = no_grid(x.len(), &[nx, ny]) {
        return Ok(Err(e));
    }
    along(&mut x, nx as usize, 1, false)?;
    along(&mut x, ny as usize, nx as usize, false)?;
    parts(&x)
}

/// The transform, or its inverse, of a grid whose entry `(x, y, z)` is at
/// `(x * ny + y) * nz + z`.
fn fft3_f32(
    re: &[f32],
    im: &[f32],
    nx: u64,
    ny: u64,
    nz: u64,
    inverse: bool,
) -> Given<(Floats, Floats)> {
    let Some(mut x) = pairs(re, im)? else {
        return Ok(Err((2, 0)));
    };
    if let Some(e) = no_grid(x.len(), &[nx, ny, nz]) {
        return Ok(Err(e));
    }
    let (nx, ny, nz) = (nx as usize, ny as usize, nz as usize);
    along(&mut x, nz, 1, inverse)?;
    along(&mut x, ny, nz, inverse)?;
    along(&mut x, nx, ny * nz, inverse)?;
    parts(&x)
}

/// The transform of `x`, whose length is no power of two, by transforms of
/// at least twice that length (Bluestein's method).
fn bluestein(x: &[C32], inverse: bool) -> Result<Vec<C32>, Fault> {
    let n = x.len();
    let m = (2 * n - 1).next_power_of_two();
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut chirp = room(n)?;
    let (mut a, mut b) = (blank(m, (0.0f32, 0.0f32))?, blank(m, (0.0f32, 0.0f32))?);
    for (i, x) in x.iter().enumerate() {
        let (cos, sin) = turn(i as u128 * i as u128, 2 * n as u128);
        let c = (cos as f32, (sign * sin + 0.0) as f32);
        chirp.push(c);
        a[i] = times(*x, c);
        b[i] = (c.0, -c.1);
        b[(m - i) % m] = b[i];
    }
    let w = twiddles(m)?;
    transform(&mut a, &w, false);
    transform(&mut b, &w, false);
    for (a, b) in a.iter_mut().zip(&b) {
        *a = times(*a, *b);
    }
    transform(&mut a, &w, true);
    a.truncate(n);
    let scale = if inverse { 1.0 / n as f32 } else { 1.0 };
    for (a, c) in a.iter_mut().zip(&chirp) {
        let y = times(*c, *a);
        *a = (y.0 * scale, y.1 * scale);
    }
    Ok(a)
}

/// The transform, or its inverse, of a vector of any length but 0.
fn dft_f32(re: &[f32], im: &[f32], inverse: bool) -> Given<(Floats, Floats)> {
    if re.is_empty() || re.len().is_power_of_two() {
        return fft_f32(re, im, inverse);
    }
    match pairs(re, im)? {
        Some(x) => parts(&bluestein(&x, inverse)?),
        None => Ok(Err((2, 0))),
    }
}
