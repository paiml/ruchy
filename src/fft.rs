//! The Fourier-transform built-ins of the prelude, over aprender's FFT.
//!
//! A complex vector is two `Vec f32` of one length: its real parts and
//! its imaginary parts. Each function here checks what the aprender
//! function requires before it calls it, so no input makes one panic or
//! ask for a table larger than its input. The transforms use no function
//! of the host math library, so a result has the same bits on every host.

use crate::aprender::{bad, err, floats, ok_floats, room, size, variant, Float, OK};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;
use trueno_fft::{
    bluestein_fft, fft_2d, fft_3d, fft_batched, fft_c2r, fft_r2c, ifft_3d, Complex, FftError,
    FftPlan,
};

/// The variants of `FftError`, by index.
const NO_SAMPLES: u32 = 0;
const NOT_POWER_OF_TWO: u32 = 1;
const LENGTH_MISMATCH: u32 = 2;

type Answer = Result<Value, Fault>;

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
        _ => return crate::rand::call(prim, args),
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

#[cfg(test)]
mod tests {
    use super::*;

    const ERR: u32 = 1;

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
                2 => f32::NEG_INFINITY,
                3 => f32::MAX,
                4 => f32::from_bits(self.next() as u32),
                _ => (self.below(2001) as f32 - 1000.0) / 8.0,
            }
        }

        fn floats(&mut self, len: usize) -> Value {
            Value::agg((0..len).map(|_| Value::F32(self.float())).collect())
        }

        /// A size: mostly a small power of two, sometimes any small
        /// number, and now and then one far too large.
        fn size(&mut self) -> u64 {
            match self.below(16) {
                0 => self.below(40),
                1 => 1 << self.below(64),
                2 => self.next(),
                _ => 1 << self.below(4),
            }
        }
    }

    fn vector(xs: &[f32]) -> Value {
        Value::agg(xs.iter().map(|x| Value::F32(*x)).collect())
    }

    /// What a transform gave: the vectors of an `Ok`, or the index of
    /// the error and the `Nat` it carries.
    type Outcome = Result<Vec<Vec<f32>>, (u32, Option<u64>)>;

    fn outcome(v: &Value) -> Outcome {
        let Value::Variant(index, fields) = v else {
            panic!("not a Result");
        };
        let inner = &fields[0];
        if *index == ERR {
            let Value::Variant(which, carried) = inner else {
                panic!("not an error");
            };
            return Err((*which, carried.as_slice().first().map(|n| size(n).unwrap())));
        }
        Ok(match inner {
            Value::Agg(items) if matches!(items.first(), Some(Value::Agg(_))) => items
                .as_slice()
                .iter()
                .map(|v| floats(v).unwrap())
                .collect(),
            one => vec![floats(one).unwrap()],
        })
    }

    fn run(prim: Prim, args: &[Value]) -> Outcome {
        outcome(&call(prim, args).unwrap().unwrap())
    }

    const NONE: (u32, Option<u64>) = (NO_SAMPLES, None);
    const WRONG: (u32, Option<u64>) = (LENGTH_MISMATCH, None);

    fn odd(n: u64) -> (u32, Option<u64>) {
        (NOT_POWER_OF_TWO, Some(n))
    }

    fn bits(xs: &[Vec<f32>]) -> Vec<Vec<u32>> {
        xs.iter()
            .map(|x| x.iter().map(|v| v.to_bits()).collect())
            .collect()
    }

    #[test]
    fn only_the_transforms_are_run_here() {
        assert!(call(Prim::Sum, &[vector(&[1.0])]).is_none());
        assert!(call(Prim::Trsm, &[]).is_none());
    }

    #[test]
    fn a_transform_of_four_points_is_exact_and_its_inverse_gives_them_back() {
        let x = [1.0, 2.0, 3.0, 4.0];
        let zero = [0.0; 4];
        let got = run(Prim::Fft, &[vector(&x), vector(&zero)]).unwrap();
        assert_eq!(got, [[10.0, -2.0, -2.0, -2.0], [0.0, 2.0, 0.0, -2.0]]);
        let back = run(Prim::Ifft, &[vector(&got[0]), vector(&got[1])]).unwrap();
        assert_eq!(back, [x, zero]);
        // Bluestein's method hands a power of two to the same code.
        let same = run(Prim::Dft, &[vector(&x), vector(&zero), Value::Bool(false)]).unwrap();
        assert_eq!(bits(&same), bits(&got));
        let args = [vector(&got[0]), vector(&got[1]), Value::Bool(true)];
        assert_eq!(bits(&run(Prim::Dft, &args).unwrap()), bits(&back));
    }

    #[test]
    fn the_real_transform_keeps_half_and_its_inverse_gives_the_signal_back() {
        let half = run(Prim::Rfft, &[vector(&[1.0, 2.0, 3.0, 4.0])]).unwrap();
        assert_eq!(half, [[10.0, -2.0, -2.0], [0.0, 2.0, 0.0]]);
        let args = [vector(&half[0]), vector(&half[1]), Value::Nat(4)];
        assert_eq!(run(Prim::Irfft, &args).unwrap(), [[1.0, 2.0, 3.0, 4.0]]);
        let one = run(Prim::Rfft, &[vector(&[7.0])]).unwrap();
        assert_eq!(one, [[7.0], [0.0]]);
    }

    #[test]
    fn grids_and_batches_are_exact() {
        let x = vector(&[1.0, 2.0, 3.0, 4.0]);
        let zero = vector(&[0.0; 4]);
        let two = Value::Nat(2);
        let got = run(
            Prim::Fft2,
            &[x.clone(), zero.clone(), two.clone(), two.clone()],
        );
        assert_eq!(got.unwrap(), [[10.0, -2.0, -4.0, 0.0], [0.0; 4]]);
        let no = Value::Bool(false);
        let args = [x, zero, two.clone(), two.clone(), no];
        let got = run(Prim::FftBatched, &args).unwrap();
        assert_eq!(got, [[3.0, -1.0, 7.0, -1.0], [0.0; 4]]);
        let back = [
            vector(&got[0]),
            vector(&got[1]),
            two.clone(),
            two.clone(),
            Value::Bool(true),
        ];
        let back = run(Prim::FftBatched, &back).unwrap();
        assert_eq!(back, [[1.0, 2.0, 3.0, 4.0], [0.0; 4]]);

        let cube = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let args = [
            vector(&cube),
            vector(&[0.0; 8]),
            two.clone(),
            two.clone(),
            two.clone(),
        ];
        let got = run(Prim::Fft3, &args).unwrap();
        let want = [36.0, -4.0, -8.0, 0.0, -16.0, 0.0, 0.0, 0.0];
        assert_eq!(got, [want, [0.0; 8]]);
        let args = [
            vector(&got[0]),
            vector(&got[1]),
            two.clone(),
            two.clone(),
            two,
        ];
        assert_eq!(run(Prim::Ifft3, &args).unwrap(), [cube, [0.0; 8]]);
    }

    #[test]
    fn any_length_is_transformed_by_dft() {
        // Three points: X[0] is the sum, and the inverse is close.
        let x = vector(&[1.0, 2.0, 3.0]);
        let zero = vector(&[0.0; 3]);
        let got = run(Prim::Dft, &[x, zero, Value::Bool(false)]).unwrap();
        assert!((got[0][0] - 6.0).abs() < 1e-4 && got[1][0].abs() < 1e-4);
        assert!((got[0][1] + 1.5).abs() < 1e-4 && (got[1][1] - 0.866_025_4).abs() < 1e-4);
        let args = [vector(&got[0]), vector(&got[1]), Value::Bool(true)];
        let back = run(Prim::Dft, &args).unwrap();
        for (got, want) in back[0].iter().zip([1.0, 2.0, 3.0]) {
            assert!((got - want).abs() < 1e-4);
        }
    }

    #[test]
    fn each_refusal_is_typed_and_in_the_stated_order() {
        let v = |n: usize| vector(&vec![1.0; n]);
        let nat = Value::Nat;
        let no = || Value::Bool(false);
        // Two parts that differ in length are refused first.
        for prim in [Prim::Fft, Prim::Ifft] {
            assert_eq!(run(prim, &[v(0), v(3)]), Err(WRONG));
            assert_eq!(run(prim, &[v(0), v(0)]), Err(NONE));
            assert_eq!(run(prim, &[v(6), v(6)]), Err(odd(6)));
        }
        assert_eq!(run(Prim::Rfft, &[v(0)]), Err(NONE));
        assert_eq!(run(Prim::Rfft, &[v(5)]), Err(odd(5)));

        assert_eq!(run(Prim::Irfft, &[v(1), v(2), nat(0)]), Err(WRONG));
        assert_eq!(run(Prim::Irfft, &[v(1), v(1), nat(0)]), Err(NONE));
        assert_eq!(run(Prim::Irfft, &[v(2), v(2), nat(3)]), Err(odd(3)));
        assert_eq!(run(Prim::Irfft, &[v(3), v(3), nat(8)]), Err(WRONG));
        // No table is built for a length that the input does not have.
        assert_eq!(run(Prim::Irfft, &[v(3), v(3), nat(1 << 63)]), Err(WRONG));

        assert_eq!(run(Prim::Fft2, &[v(4), v(3), nat(2), nat(2)]), Err(WRONG));
        assert_eq!(run(Prim::Fft2, &[v(4), v(4), nat(0), nat(2)]), Err(NONE));
        assert_eq!(run(Prim::Fft2, &[v(4), v(4), nat(2), nat(4)]), Err(WRONG));
        assert_eq!(run(Prim::Fft2, &[v(6), v(6), nat(3), nat(2)]), Err(odd(3)));
        let huge = nat(1 << 63);
        assert_eq!(
            run(Prim::Fft2, &[v(4), v(4), huge.clone(), huge.clone()]),
            Err(WRONG)
        );
        for prim in [Prim::Fft3, Prim::Ifft3] {
            let args = [v(8), v(8), nat(2), nat(0), nat(2)];
            assert_eq!(run(prim, &args), Err(NONE));
            let args = [v(8), v(8), nat(2), nat(2), nat(4)];
            assert_eq!(run(prim, &args), Err(WRONG));
            let args = [v(12), v(12), nat(2), nat(3), nat(2)];
            assert_eq!(run(prim, &args), Err(odd(3)));
            let args = [v(8), v(8), huge.clone(), huge.clone(), nat(4)];
            assert_eq!(run(prim, &args), Err(WRONG));
        }

        let b = Prim::FftBatched;
        assert_eq!(run(b, &[v(1), v(2), nat(2), nat(1), no()]), Err(WRONG));
        assert_eq!(run(b, &[v(0), v(0), nat(0), nat(0), no()]), Err(NONE));
        assert_eq!(run(b, &[v(3), v(3), nat(3), nat(1), no()]), Err(odd(3)));
        assert_eq!(run(b, &[v(4), v(4), nat(2), nat(3), no()]), Err(WRONG));
        assert_eq!(
            run(b, &[v(4), v(4), huge.clone(), huge.clone(), no()]),
            Err(WRONG)
        );
        // No vector of a length no input bounds: empty, and no table.
        let empty: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
        assert_eq!(
            run(b, &[v(0), v(0), huge.clone(), nat(0), no()]),
            Ok(empty.to_vec())
        );
        assert_eq!(run(b, &[v(1), v(1), huge, nat(0), no()]), Err(WRONG));

        assert_eq!(run(Prim::Dft, &[v(1), v(2), no()]), Err(WRONG));
        assert_eq!(run(Prim::Dft, &[v(0), v(0), no()]), Err(NONE));
    }

    #[test]
    fn a_value_of_the_wrong_kind_is_an_internal_fault() {
        let v = vector(&[1.0]);
        let bad = [v.clone(), v.clone(), Value::Nat(1)];
        assert!(matches!(
            call(Prim::Dft, &bad),
            Some(Err(Fault::Internal(_)))
        ));
        let bad = [
            v.clone(),
            v.clone(),
            Value::Nat(1),
            Value::Nat(1),
            Value::Nat(0),
        ];
        assert!(matches!(
            call(Prim::FftBatched, &bad),
            Some(Err(Fault::Internal(_)))
        ));
        let bad = [v.clone(), v, Value::Bool(true)];
        assert!(matches!(
            call(Prim::Irfft, &bad),
            Some(Err(Fault::Internal(_)))
        ));
        assert!(matches!(
            call(Prim::Rfft, &[Value::Nat(1)]),
            Some(Err(Fault::Internal(_)))
        ));
    }

    #[test]
    fn a_nan_in_a_result_is_the_canonical_one() {
        let strange = f32::from_bits(0xFFC0_1234);
        let got = run(Prim::Fft, &[vector(&[strange]), vector(&[0.0])]).unwrap();
        assert_eq!(got[0][0].to_bits(), f32::NAN.to_bits());
    }

    /// The arguments of one round: with `right` every length agrees with
    /// the sizes, and the sizes are small powers of two.
    fn round(gen: &mut Gen, prim: Prim, right: bool) -> Vec<Value> {
        let pow = |gen: &mut Gen| 1_u64 << gen.below(4);
        let any = |gen: &mut Gen| if right { pow(gen) } else { gen.size() };
        let dims: Vec<u64> = match prim {
            Prim::Fft2 | Prim::FftBatched => vec![any(gen), any(gen)],
            Prim::Fft3 | Prim::Ifft3 => vec![any(gen), any(gen), any(gen)],
            Prim::Irfft => vec![any(gen)],
            _ => Vec::new(),
        };
        let fitting = match prim {
            Prim::Irfft => dims[0] / 2 + 1,
            Prim::Dft => 1 + gen.below(24),
            _ if dims.is_empty() => pow(gen),
            _ => dims.iter().fold(1_u64, |p, n| p.saturating_mul(*n)),
        };
        let len = if right || (gen.below(2) == 0 && fitting <= 512) {
            fitting as usize
        } else {
            gen.below(40) as usize
        };
        let other = if right || gen.below(8) != 0 {
            len
        } else {
            gen.below(40) as usize
        };
        let mut args = vec![gen.floats(len)];
        if prim != Prim::Rfft {
            args.push(gen.floats(other));
        }
        args.extend(dims.into_iter().map(Value::Nat));
        if matches!(prim, Prim::FftBatched | Prim::Dft) {
            args.push(Value::Bool(gen.below(2) == 0));
        }
        args
    }

    /// The audit of the transforms: 1,000,000 rounds of inputs of every
    /// kind the types allow, and none panics or runs out of memory. In
    /// half the rounds every length is right, and there the transform
    /// is not refused and its result has the length the contract states.
    #[test]
    fn one_million_inputs_and_no_transform_panics() {
        const ALL: [Prim; 9] = [
            Prim::Fft,
            Prim::Ifft,
            Prim::Rfft,
            Prim::Irfft,
            Prim::Fft2,
            Prim::Fft3,
            Prim::Ifft3,
            Prim::FftBatched,
            Prim::Dft,
        ];
        let mut gen = Gen(0x9E37_79B9_7F4A_7C15);
        let mut accepted = 0_u32;
        for i in 0..1_000_000_u64 {
            let prim = ALL[(i % 9) as usize];
            let right = gen.below(2) == 0;
            let args = round(&mut gen, prim, right);
            assert_eq!(args.len(), prim.arity());
            let given = floats::<f32>(&args[0]).unwrap().len();
            let got = run(prim, &args);
            if right {
                let parts = got.unwrap_or_else(|e| panic!("round {i}: refused with {e:?}"));
                let want = match prim {
                    Prim::Rfft => given / 2 + 1,
                    Prim::Irfft => size(&args[2]).unwrap() as usize,
                    _ => given,
                };
                assert_eq!(parts.len(), if prim == Prim::Irfft { 1 } else { 2 });
                assert!(parts.iter().all(|p| p.len() == want), "round {i}");
                accepted += 1;
            } else if let Err((which, _)) = got {
                assert!(which <= LENGTH_MISMATCH, "round {i}");
            }
        }
        assert!(accepted > 400_000);
    }
}
