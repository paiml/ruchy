//! The transforms by aprender-fft.

use super::*;
use trueno_fft::{
    bluestein_fft, fft_2d, fft_3d, fft_batched, fft_c2r, fft_r2c, ifft_3d, Complex, FftError,
    FftPlan,
};

/// The variants of `FftError`, by index.
const NO_SAMPLES: u32 = 0;
const NOT_POWER_OF_TWO: u32 = 1;
const LENGTH_MISMATCH: u32 = 2;

/// A transform of a plan: `FftPlan::forward` or `FftPlan::inverse`.
type Planned = fn(&FftPlan, &[Complex], &mut [Complex]) -> Result<(), FftError>;

/// Runs the built-in `prim` if it is one of the transforms. `args` has
/// as many values as the built-in takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    Some(match prim {
        Prim::Fft => planned(args, FftPlan::forward),
        Prim::Ifft => planned(args, FftPlan::inverse),
        Prim::Rfft => real_forward(args),
        Prim::Irfft => real_inverse(args),
        Prim::Fft2 => grid(args, |x, out, s| fft_2d(x, out, s[0], s[1])),
        Prim::Fft3 => grid(args, |x, out, s| fft_3d(x, out, s[0], s[1], s[2])),
        Prim::Ifft3 => grid(args, |x, out, s| ifft_3d(x, out, s[0], s[1], s[2])),
        Prim::FftBatched => batched(args),
        Prim::Dft => any_length(args),
        _ => return rand::call(prim, args),
    })
}

fn no_samples() -> Answer {
    Ok(err(NO_SAMPLES, Vec::new()))
}

fn not_power_of_two(n: u64) -> Answer {
    Ok(err(NOT_POWER_OF_TWO, vec![Value::Nat(n)]))
}

fn mismatch() -> Answer {
    Ok(err(LENGTH_MISMATCH, Vec::new()))
}

/// The `Err` of the primitive for an error of aprender.
fn refused(e: &FftError) -> Answer {
    match e {
        FftError::ZeroLength => no_samples(),
        FftError::NotPowerOfTwo(n) => not_power_of_two(u64::try_from(*n).unwrap_or(u64::MAX)),
        _ => mismatch(),
    }
}

/// The complex vector with real parts `re` and imaginary parts `im`, or
/// `None` if the two are not of one length.
fn complex(re: &Value, im: &Value) -> Result<Option<Vec<Complex>>, Fault> {
    let (re, im): (Vec<f32>, Vec<f32>) = (floats(re)?, floats(im)?);
    if re.len() != im.len() {
        return Ok(None);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(re.len()).map_err(|_| Fault::Memory)?;
    out.extend(re.iter().zip(&im).map(|(&re, &im)| Complex::new(re, im)));
    Ok(Some(out))
}

/// `len` complex zeros, for aprender to write its result over.
fn blank(len: usize) -> Result<Vec<Complex>, Fault> {
    let mut out = Vec::new();
    out.try_reserve_exact(len).map_err(|_| Fault::Memory)?;
    out.resize(len, Complex::ZERO);
    Ok(out)
}

/// Room for the working vectors of a transform: `times` vectors of `len`
/// complex numbers.
fn working_room(len: usize, times: usize) -> Result<(), Fault> {
    room(
        len.checked_mul(2)
            .and_then(|n| n.checked_mul(times))
            .ok_or(Fault::Memory)?,
    )
}

fn part(xs: &[Complex], of: fn(&Complex) -> f32) -> Answer {
    let mut out = Vec::new();
    out.try_reserve_exact(xs.len()).map_err(|_| Fault::Memory)?;
    out.extend(xs.iter().map(|x| of(x).value()));
    Ok(Value::agg(out))
}

/// `Ok` of the pair of the real parts and the imaginary parts of `xs`.
fn ok_complex(xs: &[Complex]) -> Answer {
    let pair = Value::agg(vec![part(xs, |x| x.re)?, part(xs, |x| x.im)?]);
    Ok(variant(OK, vec![pair]))
}

/// What a transform that wrote `out` gives.
fn finish(done: Result<(), FftError>, out: &[Complex]) -> Answer {
    match done {
        Ok(()) => ok_complex(out),
        Err(e) => refused(&e),
    }
}

fn flag(v: &Value) -> Result<bool, Fault> {
    match v {
        Value::Bool(b) => Ok(*b),
        _ => Err(bad("a transform given a direction that is not a Bool")),
    }
}

/// `fft re im` and `ifft re im`: the transform of a complex vector whose
/// length `n` is a power of two, and its inverse. The forward transform
/// is `X[k] = sum over j of x[j] * exp(-2 pi i j k / n)`; the inverse
/// has the other sign and divides by `n`.
///
/// `LengthMismatch` if `re` and `im` differ in length, checked first;
/// then `NoSamples` for `n = 0` and `NotPowerOfTwo n`.
fn planned(args: &[Value], run: Planned) -> Answer {
    let Some(x) = complex(&args[0], &args[1])? else {
        return mismatch();
    };
    working_room(x.len(), 2)?;
    let plan = match FftPlan::new(x.len()) {
        Ok(plan) => plan,
        Err(e) => return refused(&e),
    };
    let mut out = blank(x.len())?;
    finish(run(&plan, &x, &mut out), &out)
}

/// `rfft x`: the first `n / 2 + 1` entries of the transform of the real
/// vector `x`, whose length `n` is a power of two. The rest are their
/// conjugates. `NoSamples` for `n = 0`, and `NotPowerOfTwo n`.
fn real_forward(args: &[Value]) -> Answer {
    let x: Vec<f32> = floats(&args[0])?;
    working_room(x.len(), 4)?;
    let mut out = blank(x.len() / 2 + 1)?;
    finish(fft_r2c(&x, &mut out), &out)
}

/// `irfft re im n`: the real vector of length `n` whose transform starts
/// with the `n / 2 + 1` complex entries given; the inverse of `rfft`.
/// Only the real part of the result is kept.
///
/// `LengthMismatch` if `re` and `im` differ in length, checked first;
/// then `NoSamples` for `n = 0`, `NotPowerOfTwo n`, and `LengthMismatch`
/// if the entries are not `n / 2 + 1`.
fn real_inverse(args: &[Value]) -> Answer {
    let Some(half) = complex(&args[0], &args[1])? else {
        return mismatch();
    };
    let n = size(&args[2])?;
    if n == 0 {
        return no_samples();
    }
    if !n.is_power_of_two() {
        return not_power_of_two(n);
    }
    // Checked here, before aprender builds a table of `n / 2` entries.
    let Some(n) = usize::try_from(n).ok().filter(|n| n / 2 + 1 == half.len()) else {
        return mismatch();
    };
    working_room(n, 4)?;
    let mut out: Vec<f32> = Vec::new();
    out.try_reserve_exact(n).map_err(|_| Fault::Memory)?;
    out.resize(n, 0.0);
    match fft_c2r(&half, &mut out, n) {
        Ok(()) => ok_floats(&out),
        Err(e) => refused(&e),
    }
}

/// The sizes in `args` as the host counts, if none is zero and their
/// product is `len`. `Err` holds the `Err` of the primitive.
fn sizes(args: &[Value], len: usize) -> Result<Result<Vec<usize>, Value>, Fault> {
    let mut all = Vec::new();
    for v in args {
        all.push(size(v)?);
    }
    if all.contains(&0) {
        return Ok(Err(err(NO_SAMPLES, Vec::new())));
    }
    let mut product = Some(1_usize);
    let mut out = Vec::new();
    for n in all {
        let n = usize::try_from(n).ok();
        product = product.zip(n).and_then(|(p, n)| p.checked_mul(n));
        out.extend(n);
    }
    Ok(if product == Some(len) {
        Ok(out)
    } else {
        Err(err(LENGTH_MISMATCH, Vec::new()))
    })
}

/// `fft2 re im nx ny`, `fft3 re im nx ny nz` and `ifft3 re im nx ny nz`:
/// the transform along every axis of a grid, and for three axes its
/// inverse. Each size is a power of two. In `fft2` a row has `nx`
/// entries and there are `ny` rows; in `fft3` the entry `(ix, iy, iz)`
/// is at `ix * ny * nz + iy * nz + iz`.
///
/// `LengthMismatch` if `re` and `im` differ in length, checked first;
/// then `NoSamples` if a size is 0, `LengthMismatch` if the product of
/// the sizes is not the length, and `NotPowerOfTwo` with the size.
fn grid(
    args: &[Value],
    run: impl Fn(&[Complex], &mut [Complex], &[usize]) -> Result<(), FftError>,
) -> Answer {
    let Some(x) = complex(&args[0], &args[1])? else {
        return mismatch();
    };
    let sizes = match sizes(&args[2..], x.len())? {
        Ok(sizes) => sizes,
        Err(refusal) => return Ok(refusal),
    };
    working_room(x.len(), 4)?;
    let mut out = blank(x.len())?;
    finish(run(&x, &mut out, &sizes), &out)
}

/// `fft_batched re im n count inverse`: the transform, or with `inverse`
/// the inverse transform, of each of `count` vectors of length `n` laid
/// end to end. `n` is a power of two.
///
/// `LengthMismatch` if `re` and `im` differ in length, checked first;
/// then `NoSamples` for `n = 0`, `NotPowerOfTwo n`, and `LengthMismatch`
/// if the length is not `n * count`. With `count = 0` the result is
/// empty.
fn batched(args: &[Value]) -> Answer {
    let Some(x) = complex(&args[0], &args[1])? else {
        return mismatch();
    };
    let (n, count) = (size(&args[2])?, size(&args[3])?);
    let inverse = flag(&args[4])?;
    if n == 0 {
        return no_samples();
    }
    if !n.is_power_of_two() {
        return not_power_of_two(n);
    }
    // With no vector aprender would still build a table of `n / 2`
    // entries, for an `n` that no input bounds. Answered before `n` is
    // counted as the host counts, so every host says the same.
    if count == 0 {
        return if x.is_empty() {
            ok_complex(&[])
        } else {
            mismatch()
        };
    }
    let fits = usize::try_from(n)
        .ok()
        .zip(usize::try_from(count).ok())
        .filter(|(n, count)| n.checked_mul(*count) == Some(x.len()));
    let Some((n, count)) = fits else {
        return mismatch();
    };
    working_room(x.len(), 2)?;
    let mut out = blank(x.len())?;
    finish(fft_batched(&x, &mut out, n, count, inverse), &out)
}

/// `dft re im inverse`: the transform, or with `inverse` the inverse
/// transform, of a complex vector of any length but 0, by Bluestein's
/// method. For a power of two it gives the bits of `fft` and `ifft`.
///
/// `LengthMismatch` if `re` and `im` differ in length, checked first;
/// then `NoSamples` for an empty vector.
fn any_length(args: &[Value]) -> Answer {
    let Some(x) = complex(&args[0], &args[1])? else {
        return mismatch();
    };
    let inverse = flag(&args[2])?;
    // Bluestein works on vectors of up to four times the length.
    working_room(x.len(), 24)?;
    let mut out = blank(x.len())?;
    finish(bluestein_fft(&x, &mut out, inverse), &out)
}
