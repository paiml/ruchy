//! The random-number built-ins of the prelude, over aprender's
//! counter-based generators.
//!
//! Neither keeps state: a result is a function of a key and a counter,
//! so a program asks for the numbers at any counter in any order, on
//! any number of threads, and gets the same bits on every host.

use crate::aprender::{bad, size, variant};
use crate::code::Prim;
use crate::value::Value;
use crate::vm::Fault;
use trueno_rand::{Philox4x32, Threefry4x64};

/// The variants of `Option`, by index.
const NONE: u32 = 0;
const SOME: u32 = 1;

type Answer = Result<Value, Fault>;

/// Runs the built-in `prim` if it is one of the generators. `args` has
/// as many values as the built-in takes.
pub(crate) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    Some(match prim {
        Prim::Philox => philox(&args[0], &args[1]),
        Prim::Threefry => threefry(&args[0], &args[1]),
        Prim::ThreefryF64 => threefry_f64(&args[0], &args[1]),
        _ => return crate::tensor::call(prim, args),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn nats(xs: &[u64]) -> Value {
        vector(xs.iter().copied())
    }

    /// The words of a result: of the vector, or of the `Some` of one.
    fn out(v: &Value) -> Option<Vec<u64>> {
        let items = match v {
            Value::Variant(NONE, _) => return None,
            Value::Variant(_, fields) => &fields[0],
            other => other,
        };
        let Value::Agg(items) = items else {
            panic!("not a vector");
        };
        Some(items.as_slice().iter().map(|n| size(n).unwrap()).collect())
    }

    fn run(prim: Prim, key: &[u64], counter: &[u64]) -> Option<Vec<u64>> {
        out(&call(prim, &[nats(key), nats(counter)]).unwrap().unwrap())
    }

    #[test]
    fn only_the_generators_are_run_here() {
        assert!(call(Prim::Sum, &[nats(&[1])]).is_none());
        assert!(call(Prim::Fft, &[]).is_none());
    }

    #[test]
    fn philox_gives_the_published_known_answers() {
        let got = run(Prim::Philox, &[0; 2], &[0; 4]).unwrap();
        assert_eq!(got, [0x6627_e8d5, 0xe169_c58d, 0xbc57_ac4c, 0x9b00_dbd8]);
        let all = u64::from(u32::MAX);
        let got = run(Prim::Philox, &[all; 2], &[all; 4]).unwrap();
        assert_eq!(got, [0x408f_276d, 0x41c8_3b0e, 0xa20b_c7c6, 0x6d54_51fd]);
    }

    #[test]
    fn philox_refuses_a_word_that_is_not_32_bits() {
        assert_eq!(run(Prim::Philox, &[1 << 32, 0], &[0; 4]), None);
        assert_eq!(run(Prim::Philox, &[0, u64::MAX], &[0; 4]), None);
        for at in 0..4 {
            let mut counter = [0; 4];
            counter[at] = 1 << 32;
            assert_eq!(run(Prim::Philox, &[0; 2], &counter), None);
        }
    }

    #[test]
    fn threefry_gives_the_published_known_answers() {
        let got = run(Prim::Threefry, &[0; 4], &[0; 4]).unwrap();
        let want = [
            0x0921_8ebd_e6c8_5537,
            0x5594_1f52_66d8_6105,
            0x4bd2_5e16_2824_34dc,
            0xee29_ec84_6bd2_e40b,
        ];
        assert_eq!(got, want);
        let got = run(Prim::Threefry, &[u64::MAX; 4], &[u64::MAX; 4]).unwrap();
        let want = [
            0x29c2_4097_942b_ba1b,
            0x0371_bbfb_0f6f_4e11,
            0x3c23_1ffa_33f8_3a1c,
            0xcd29_113f_de32_d168,
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn a_vector_of_the_wrong_shape_is_an_internal_fault() {
        let internal =
            |prim, args: &[Value]| matches!(call(prim, args), Some(Err(Fault::Internal(_))));
        // The types give the lengths, so only a defect of the machine
        // reaches these.
        assert!(internal(Prim::Philox, &[nats(&[0; 3]), nats(&[0; 4])]));
        assert!(internal(Prim::Philox, &[nats(&[0; 2]), nats(&[0; 5])]));
        assert!(internal(Prim::Threefry, &[nats(&[0; 4]), nats(&[0; 3])]));
        assert!(internal(Prim::Threefry, &[Value::Nat(0), nats(&[0; 4])]));
        assert!(internal(
            Prim::Threefry,
            &[nats(&[0; 4]), Value::agg(vec![Value::Bool(true); 4])]
        ));
    }

    /// The audit of the generators: 1,000,000 keys and counters of every
    /// kind the types allow, and none panics. Philox is refused exactly
    /// when a word is too large, and each result is four words of the
    /// width of the generator.
    #[test]
    fn one_million_inputs_and_no_generator_panics() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = move || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut refused = 0_u32;
        for i in 0..1_000_000_u32 {
            let mut word = |narrow: bool| match next() % 8 {
                0 => 0,
                1 => u64::MAX,
                2 => u64::from(u32::MAX),
                3 => 1 << 32,
                _ if narrow => next() >> 32,
                _ => next(),
            };
            if i % 2 == 0 {
                let narrow = i % 4 == 0;
                let key = [word(narrow), word(narrow)];
                let counter = [word(narrow), word(narrow), word(narrow), word(narrow)];
                let fits = key
                    .iter()
                    .chain(&counter)
                    .all(|w| *w <= u64::from(u32::MAX));
                match run(Prim::Philox, &key, &counter) {
                    Some(got) => {
                        assert!(fits, "round {i}");
                        assert!(got.len() == 4 && got.iter().all(|w| *w <= u64::from(u32::MAX)));
                    }
                    None => {
                        assert!(!fits, "round {i}");
                        refused += 1;
                    }
                }
            } else {
                let key = [word(false), word(false), word(false), word(false)];
                let counter = [word(false), word(false), word(false), word(false)];
                assert_eq!(run(Prim::Threefry, &key, &counter).unwrap().len(), 4);
            }
        }
        assert!(refused > 100_000);
    }
}
