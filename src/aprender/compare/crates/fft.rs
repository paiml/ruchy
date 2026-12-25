//! The transforms by aprender-fft.

use super::*;
use trueno_fft::{
    bluestein_fft, fft_2d, fft_3d, fft_batched, fft_c2r, fft_r2c, ifft_3d, Complex, FftError,
    FftPlan,
};

/// The variants of the prelude's `FftError`, by index.
const NO_SAMPLES: u32 = 0;
const NOT_POWER_OF_TWO: u32 = 1;
const LENGTH_MISMATCH: u32 = 2;

fn refused(e: &FftError) -> Answer {
    match e {
        FftError::ZeroLength => no(NO_SAMPLES),
        FftError::NotPowerOfTwo(n) => at(NOT_POWER_OF_TWO, *n),
        _ => no(LENGTH_MISMATCH),
    }
}

/// What a built-in gives if `run` writes `len` complex numbers.
fn by(len: usize, run: impl FnOnce(&mut [Complex]) -> Result<(), FftError>) -> Answer {
    let mut out = vec![Complex::ZERO; len];
    match run(&mut out) {
        Ok(()) => {
            let part = |of: fn(&Complex) -> f32| out.iter().map(of).collect::<Vec<f32>>();
            ok(&(part(|x| x.re), part(|x| x.im)))
        }
        Err(e) => refused(&e),
    }
}

/// Runs the built-in `prim` if it is one of the transforms.
pub(super) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    let given = Args(args);
    if prim == Prim::Rfft {
        let x = given.f32s(0);
        return Some(by(x.len() / 2 + 1, |out| fft_r2c(&x, out)));
    }
    if !matches!(
        prim,
        Prim::Fft
            | Prim::Ifft
            | Prim::Irfft
            | Prim::Fft2
            | Prim::Fft3
            | Prim::Ifft3
            | Prim::FftBatched
            | Prim::Dft
    ) {
        return rand::call(prim, args);
    }
    let (re, im) = (given.f32s(0), given.f32s(1));
    if re.len() != im.len() {
        return Some(no(LENGTH_MISMATCH));
    }
    let x: Vec<Complex> = (re.iter().zip(&im))
        .map(|(re, im)| Complex::new(*re, *im))
        .collect();
    let len = x.len();
    let n = |k| given.count(k);
    let plan = || FftPlan::new(len);
    Some(match prim {
        Prim::Fft => by(len, |out| plan()?.forward(&x, out)),
        Prim::Ifft => by(len, |out| plan()?.inverse(&x, out)),
        Prim::Dft => by(len, |out| bluestein_fft(&x, out, given.flag(2))),
        // A length no vector here has is refused before aprender makes a
        // table for it.
        Prim::Irfft | Prim::FftBatched if given.nat(2) == 0 => no(NO_SAMPLES),
        Prim::Irfft | Prim::FftBatched if !given.nat(2).is_power_of_two() => {
            at(NOT_POWER_OF_TWO, n(2))
        }
        Prim::Irfft if given.nat(2) / 2 + 1 != len as u64 => no(LENGTH_MISMATCH),
        Prim::Irfft => {
            let mut out = vec![0.0; n(2)];
            match fft_c2r(&x, &mut out, n(2)) {
                Ok(()) => ok(&out),
                Err(e) => refused(&e),
            }
        }
        Prim::FftBatched if !come_to(&[given.nat(2), given.nat(3)], len) => no(LENGTH_MISMATCH),
        Prim::FftBatched if len == 0 => by(0, |_| Ok(())),
        Prim::FftBatched => by(len, |out| fft_batched(&x, out, n(2), n(3), given.flag(4))),
        _ => {
            let sizes: Vec<u64> = (2..args.len()).map(|k| given.nat(k)).collect();
            if sizes.contains(&0) {
                return Some(no(NO_SAMPLES));
            }
            if !come_to(&sizes, len) {
                return Some(no(LENGTH_MISMATCH));
            }
            by(len, |out| match prim {
                Prim::Fft2 => fft_2d(&x, out, n(2), n(3)),
                Prim::Fft3 => fft_3d(&x, out, n(2), n(3), n(4)),
                _ => ifft_3d(&x, out, n(2), n(3), n(4)),
            })
        }
    })
}
