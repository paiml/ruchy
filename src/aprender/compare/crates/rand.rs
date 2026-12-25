//! The generators by aprender-rand.

use super::*;
use trueno_rand::{Philox4x32, Threefry4x64};

/// The variants of `Option`, by index.
const NONE: u32 = 0;
const SOME: u32 = 1;

/// Runs the built-in `prim` if it is one of the generators. `args` has
/// as many values as the built-in takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    Some(match prim {
        Prim::Philox => philox(&args[0], &args[1]),
        Prim::Threefry => threefry(&args[0], &args[1]),
        Prim::ThreefryF64 => threefry_f64(&args[0], &args[1]),
        _ => return tensor::call(prim, args),
    })
}

/// The `N` words of a vector the type gives exactly `N` entries.
fn words<const N: usize>(v: &Value) -> Result<[u64; N], Fault> {
    let wrong = || bad("a generator given a vector that is not N words");
    let Value::Agg(items) = v else {
        return Err(wrong());
    };
    let mut out = [0_u64; N];
    if items.len() != N {
        return Err(wrong());
    }
    for (slot, item) in out.iter_mut().zip(items.as_slice()) {
        *slot = size(item)?;
    }
    Ok(out)
}

fn vector(words: impl Iterator<Item = u64>) -> Value {
    Value::agg(words.map(Value::Nat).collect())
}

/// The words as 32-bit words, if each is below 2^32.
fn narrow<const N: usize>(words: [u64; N]) -> Option<[u32; N]> {
    let mut out = [0_u32; N];
    for (slot, word) in out.iter_mut().zip(words) {
        *slot = u32::try_from(word).ok()?;
    }
    Some(out)
}

/// `philox key counter`: the four 32-bit words of Philox 4x32-10 for a
/// key of two 32-bit words and a counter of four. `None` if a word of
/// the key or of the counter is 2^32 or more.
fn philox(key: &Value, counter: &Value) -> Answer {
    let (key, counter) = (words::<2>(key)?, words::<4>(counter)?);
    let (Some(key), Some(counter)) = (narrow(key), narrow(counter)) else {
        return Ok(variant(NONE, Vec::new()));
    };
    let out = Philox4x32::generate_at(key, counter);
    Ok(variant(SOME, vec![vector(out.into_iter().map(u64::from))]))
}

/// `threefry key counter`: the four 64-bit words of Threefry 4x64-20
/// for a key of four 64-bit words and a counter of four. It requires
/// nothing: every key and counter has a result.
fn threefry(key: &Value, counter: &Value) -> Answer {
    let out = Threefry4x64::generate_at(words(key)?, words(counter)?);
    Ok(vector(out.into_iter()))
}

/// `threefry_f64 key counter`: four uniform `f64` values in `[0.0, 1.0)`
/// derived from Threefry 4x64-20 via `((word >> 11) as f64) * 2^-53`.
fn threefry_f64(key: &Value, counter: &Value) -> Answer {
    const SCALE: f64 = 1.0 / 9_007_199_254_740_992.0;
    let out = Threefry4x64::generate_at(words(key)?, words(counter)?);
    Ok(Value::agg(
        out.into_iter()
            .map(|w| Value::F64(((w >> 11) as f64) * SCALE))
            .collect(),
    ))
}
