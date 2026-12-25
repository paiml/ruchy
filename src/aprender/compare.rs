//! Each kernel, and the interpreter's built-in that runs it, against the
//! aprender crate it comes from. Nothing here needs `rustc`;
//! `tests/suite/rust_aprender.rs` builds programs that call the kernels.

use super::*;

mod crates;
mod fft;
mod rand;
mod solve;
mod sparse;
mod tensor;

/// A value as words: how many elements, then each; a float by its bits, and
/// every NaN alike.
trait Words {
    fn words(&self, to: &mut Vec<u64>);
}

impl Words for u64 {
    fn words(&self, to: &mut Vec<u64>) {
        to.push(*self);
    }
}

impl Words for f32 {
    fn words(&self, to: &mut Vec<u64>) {
        to.push(if self.is_nan() {
            u64::MAX
        } else {
            u64::from(self.to_bits())
        });
    }
}

impl Words for f64 {
    fn words(&self, to: &mut Vec<u64>) {
        to.push(if self.is_nan() {
            u64::MAX
        } else {
            self.to_bits()
        });
    }
}

impl<T: Words> Words for Vec<T> {
    fn words(&self, to: &mut Vec<u64>) {
        to.push(self.len() as u64);
        self.iter().for_each(|x| x.words(to));
    }
}

impl<T: Words> Words for Rc<T> {
    fn words(&self, to: &mut Vec<u64>) {
        T::words(self, to);
    }
}

/// A tuple is a vector of its fields.
macro_rules! tuple_words {
    ($n:literal: $($field:ident)+) => {
        impl<$($field: Words),+> Words for ($($field,)+) {
            #[allow(non_snake_case)]
            fn words(&self, to: &mut Vec<u64>) {
                let ($($field,)+) = self;
                to.push($n);
                $($field.words(to);)+
            }
        }
    };
}

tuple_words!(2: A B);
tuple_words!(3: A B C);
tuple_words!(6: A B C D E F);

impl Words for Value {
    fn words(&self, to: &mut Vec<u64>) {
        match self {
            Value::Nat(n) => n.words(to),
            Value::F32(x) => x.words(to),
            Value::F64(x) => x.words(to),
            Value::Agg(items) => {
                to.push(items.as_slice().len() as u64);
                items.as_slice().iter().for_each(|x| x.words(to));
            }
            Value::Str(text) => text.bytes().for_each(|b| to.push(b.into())),
            Value::Variant(which, _) => to.push(u64::from(*which)),
            _ => panic!("no kernel takes or gives this"),
        }
    }
}

/// A value for a message: numbers as they print, not as words.
fn show(v: &Value) -> String {
    match v {
        Value::Nat(n) => n.to_string(),
        Value::F32(x) => format!("{x:?}"),
        Value::F64(x) => format!("{x:?}"),
        Value::Bool(x) => x.to_string(),
        Value::Agg(items) => {
            let items: Vec<String> = items.as_slice().iter().map(show).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Str(text) => format!("{text:?}"),
        Value::Variant(which, of) => {
            let of: Vec<String> = of.as_slice().iter().map(show).collect();
            format!("V{which}({})", of.join(", "))
        }
        _ => "?".to_string(),
    }
}

/// A call for a message.
fn said(prim: Prim, args: &[Value]) -> String {
    let args: Vec<String> = args.iter().map(show).collect();
    format!("prim {} {}", prim as usize, args.join(" "))
}

/// Whether two values are the same to the last bit, that of a NaN too.
fn alike(x: &Value, y: &Value) -> bool {
    let lists =
        |x: &[Value], y: &[Value]| x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(x, y));
    match (x, y) {
        (Value::Nat(x), Value::Nat(y)) => x == y,
        (Value::F32(x), Value::F32(y)) => x.to_bits() == y.to_bits(),
        (Value::F64(x), Value::F64(y)) => x.to_bits() == y.to_bits(),
        (Value::Agg(x), Value::Agg(y)) => lists(x.as_slice(), y.as_slice()),
        (Value::Variant(i, x), Value::Variant(j, y)) => i == j && lists(x.as_slice(), y.as_slice()),
        _ => false,
    }
}

/// What the crate gives for `prim`, once the interpreter's built-in is held
/// to give the same value or the same fault.
fn by_the_crate(prim: Prim, args: &[Value]) -> Answer {
    let want = crates::call(prim, args).expect("an aprender built-in");
    let runs = call(prim, args).expect("an aprender built-in");
    let same = match (&runs, &want) {
        (Ok(runs), Ok(want)) => alike(runs, want),
        (Err(runs), Err(want)) => runs == want,
        _ => false,
    };
    let text = |x: &Answer| x.as_ref().map(show).map_err(|e| format!("{e:?}"));
    assert!(
        same,
        "{}\nruns as {:?}\nwanted  {:?}",
        said(prim, args),
        text(&runs),
        text(&want)
    );
    want
}

/// What the crate gives for `prim`: `Ok` with the words of the result,
/// or the number of the error and its field.
fn wanted(prim: Prim, args: &[Value]) -> Result<Result<Vec<u64>, (u32, u64)>, Fault> {
    let result = match by_the_crate(prim, args) {
        Ok(result) => result,
        Err(vm::Fault::Memory) => return Err(Fault::Memory),
        Err(_) => panic!("{} faults", said(prim, args)),
    };
    let Value::Variant(which, of) = &result else {
        panic!("{} gives {}", said(prim, args), show(&result))
    };
    Ok(match (which, &of.as_slice()[0]) {
        (0, x) => {
            let mut words = Vec::new();
            x.words(&mut words);
            Ok(words)
        }
        (_, Value::Variant(error, field)) => Err((
            *error,
            match field.as_slice() {
                [Value::Nat(k)] => *k,
                [] => 0,
                _ => panic!("{} gives {}", said(prim, args), show(&result)),
            },
        )),
        _ => panic!("{} gives {}", said(prim, args), show(&result)),
    })
}

/// Compares what a kernel gave with the crate. Says which error it
/// was, or that it was none.
fn same<T: Words>(
    prim: Prim,
    args: &[Value],
    given: Result<Result<T, (u32, u64)>, Fault>,
) -> Option<u32> {
    let given = given.map(|r| {
        r.map(|x| {
            let mut words = Vec::new();
            x.words(&mut words);
            words
        })
    });
    let want = wanted(prim, args);
    assert!(
        given == want,
        "{}\ngives   {given:x?}\nwanted  {want:x?}",
        said(prim, args)
    );
    match given {
        Ok(Ok(_)) => None,
        Ok(Err((error, _))) => Some(error),
        Err(_) => Some(u32::MAX),
    }
}

/// How often each outcome came up, so that a test can say it saw them all.
#[derive(Default)]
struct Seen(std::collections::BTreeMap<Option<u32>, usize>);

impl Seen {
    fn add(&mut self, outcome: Option<u32>) {
        *self.0.entry(outcome).or_default() += 1;
    }

    /// Fails unless a result and each of `errors` came up, and no others.
    fn all(&self, what: &str, errors: &[u32]) {
        let mut want: Vec<Option<u32>> = errors.iter().copied().map(Some).collect();
        want.push(None);
        want.sort_unstable();
        let got: Vec<Option<u32>> = self.0.keys().copied().collect();
        assert_eq!(got, want, "{what}: {:?}", self.0);
        assert!(self.0[&None] >= 100, "{what}: {:?}", self.0);
    }
}

/// Random numbers, always the same ones.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 8) % n
    }

    /// True once in `n` times.
    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }

    /// A number whose sums are rounded.
    fn number(&mut self) -> f64 {
        (self.below(20_001) as f64 - 10_000.0) / 3_000.0
    }

    /// A number that is seldom thought of.
    fn hard(&mut self) -> f64 {
        const HARD: [f64; 14] = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            0.0,
            -0.0,
            3e38,
            -3e38,
            1e-45,
            -1e-39,
            1e-7,
            1e-4,
            -1.0,
            1.0,
            1e20,
        ];
        HARD[self.below(HARD.len() as u64) as usize]
    }

    /// `len` numbers; in one vector of three, some are hard.
    fn numbers(&mut self, len: usize) -> Vec<f64> {
        let hard = self.one_in(3);
        (0..len)
            .map(|_| match hard && self.one_in(6) {
                true => self.hard(),
                false => self.number(),
            })
            .collect()
    }

    fn floats(&mut self, len: usize) -> Vec<f32> {
        self.numbers(len).iter().map(|x| *x as f32).collect()
    }

    /// A size that no vector here has.
    fn far(&mut self) -> u64 {
        [1 << 32, 1 << 33, 1 << 63, u64::MAX][self.below(4) as usize]
    }

    /// Mostly `n`, now and then another size, some of them far too large.
    fn near(&mut self, n: u64) -> u64 {
        match self.below(24) {
            0 => n + 1,
            1 => n.wrapping_sub(1),
            2 => self.far(),
            _ => n,
        }
    }
}

/// A vector for the interpreter.
fn vector<T: Copy>(xs: &[T], each: fn(T) -> Value) -> Value {
    Value::agg(xs.iter().map(|x| each(*x)).collect())
}

fn f32s(xs: &[f32]) -> Value {
    vector(xs, Value::F32)
}

fn f64s(xs: &[f64]) -> Value {
    vector(xs, Value::F64)
}

fn nats(xs: &[u64]) -> Value {
    vector(xs, Value::Nat)
}
