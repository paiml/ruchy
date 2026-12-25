//! The transforms.

use super::*;

/// Mostly a power of two.
fn length(gen: &mut Gen) -> usize {
    match gen.one_in(8) {
        true => gen.below(70) as usize,
        false => 1 << gen.below(8),
    }
}

/// Both parts of a vector; now and then one is longer.
fn signal(gen: &mut Gen, len: usize) -> (Vec<f32>, Vec<f32>) {
    let more = usize::from(gen.one_in(16));
    (gen.floats(len), gen.floats(len + more))
}

/// Every power of two up to 4096 once, then `many` lengths by chance.
fn lengths(gen: &mut Gen, many: usize) -> Vec<usize> {
    let mut all: Vec<usize> = (0..13).map(|k| 1 << k).collect();
    all.extend((0..many).map(|_| length(gen)));
    all
}

#[test]
fn one_vector() {
    let (mut gen, mut seen) = (Gen(11), [(); 4].map(|()| Seen::default()));
    for len in lengths(&mut gen, 1_500) {
        let (re, im) = signal(&mut gen, len);
        let args = [f32s(&re), f32s(&im)];
        seen[0].add(same(Prim::Fft, &args, fft_f32(&re, &im, false)));
        seen[1].add(same(Prim::Ifft, &args, fft_f32(&re, &im, true)));
        seen[2].add(same(Prim::Rfft, &args[..1], rfft_f32(&re)));
        let n = gen.near(len as u64);
        let half = |x: &[f32]| x[..x.len().min(x.len() / 2 + 1)].to_vec();
        let (re, im) = (half(&re), half(&im));
        let args = [f32s(&re), f32s(&im), Value::Nat(n)];
        seen[3].add(same(Prim::Irfft, &args, irfft_f32(&re, &im, n)));
    }
    seen[0].all("fft", &[0, 1, 2]);
    seen[1].all("ifft", &[0, 1, 2]);
    seen[2].all("rfft", &[0, 1]);
    seen[3].all("irfft", &[0, 1, 2]);
}

#[test]
fn any_length() {
    let (mut gen, mut seen) = (Gen(12), Seen::default());
    for len in (0..260).chain([997, 1_000, 1_024, 3_000]) {
        for inverse in [false, true] {
            let (re, im) = signal(&mut gen, len);
            let args = [f32s(&re), f32s(&im), Value::Bool(inverse)];
            seen.add(same(Prim::Dft, &args, dft_f32(&re, &im, inverse)));
        }
    }
    seen.all("dft", &[0, 2]);
}

#[test]
fn many_vectors() {
    let (mut gen, mut seen) = (Gen(13), Seen::default());
    for _ in 0..2_000 {
        let (n, count) = (length(&mut gen), gen.below(5) as usize);
        let (re, im) = signal(&mut gen, n * count);
        let (n, count) = (gen.near(n as u64), gen.near(count as u64));
        let inverse = gen.one_in(2);
        let args = [
            f32s(&re),
            f32s(&im),
            Value::Nat(n),
            Value::Nat(count),
            Value::Bool(inverse),
        ];
        seen.add(same(
            Prim::FftBatched,
            &args,
            fft_batched_f32(&re, &im, n, count, inverse),
        ));
    }
    seen.all("fft_batched", &[0, 1, 2]);
}

#[test]
fn grids() {
    let (mut gen, mut seen) = (Gen(14), [(); 3].map(|()| Seen::default()));
    let side = |gen: &mut Gen| match gen.one_in(10) {
        true => gen.below(7) as usize,
        false => 1 << gen.below(4),
    };
    for _ in 0..1_500 {
        let (x, y, z) = (side(&mut gen), side(&mut gen), side(&mut gen));
        let (nx, ny, nz) = (gen.near(x as u64), gen.near(y as u64), gen.near(z as u64));
        let (re, im) = signal(&mut gen, x * y);
        let args = [f32s(&re), f32s(&im), Value::Nat(nx), Value::Nat(ny)];
        seen[0].add(same(Prim::Fft2, &args, fft2_f32(&re, &im, nx, ny)));
        let (re, im) = signal(&mut gen, x * y * z);
        let args = [
            f32s(&re),
            f32s(&im),
            Value::Nat(nx),
            Value::Nat(ny),
            Value::Nat(nz),
        ];
        seen[1].add(same(
            Prim::Fft3,
            &args,
            fft3_f32(&re, &im, nx, ny, nz, false),
        ));
        seen[2].add(same(
            Prim::Ifft3,
            &args,
            fft3_f32(&re, &im, nx, ny, nz, true),
        ));
    }
    for (what, seen) in ["fft2", "fft3", "ifft3"].iter().zip(&seen) {
        seen.all(what, &[0, 1, 2]);
    }
}

/// Every vector of so few zeros and ones of either sign: there the sign of a
/// zero in a table shows in the result, which it does in no number by chance.
#[test]
fn signs_of_zeros() {
    const EACH: [f32; 4] = [0.0, -0.0, 1.0, -1.0];
    for len in [2, 3, 4] {
        for all in 0..1_usize << (4 * len) {
            let part = |from: usize| -> Vec<f32> {
                let digit = |k: usize| all >> (2 * (from + k)) & 3;
                (0..len).map(|k| EACH[digit(k)]).collect()
            };
            let (re, im) = (part(0), part(len));
            let args = |more: Vec<Value>| [vec![f32s(&re), f32s(&im)], more].concat();
            let (n, half) = (len as u64, 2 * (len as u64 - 1));
            for inverse in [false, true] {
                let flag = Value::Bool(inverse);
                same(Prim::Dft, &args(vec![flag]), dft_f32(&re, &im, inverse));
                if len == 3 {
                    continue;
                }
                let prim = [Prim::Fft, Prim::Ifft][usize::from(inverse)];
                same(prim, &args(vec![]), fft_f32(&re, &im, inverse));
                let prim = [Prim::Fft3, Prim::Ifft3][usize::from(inverse)];
                let sizes = vec![Value::Nat(1), Value::Nat(n), Value::Nat(1)];
                same(prim, &args(sizes), fft3_f32(&re, &im, 1, n, 1, inverse));
            }
            let given = irfft_f32(&re, &im, half);
            same(Prim::Irfft, &args(vec![Value::Nat(half)]), given);
        }
    }
}
