//! The generators by aprender-rand.

use super::*;
use trueno_rand::{Philox4x32, Threefry4x64};

pub(super) fn call(prim: Prim, args: &[Value]) -> Option<Answer> {
    let given = Args(args);
    let word = |k: usize| -> [u64; 4] { given.list(k).try_into().expect("four words") };
    Some(match prim {
        Prim::Philox => {
            let narrow = |k: usize| -> Option<Vec<u32>> {
                let words = given.list::<u64>(k);
                words.iter().map(|w| u32::try_from(*w).ok()).collect()
            };
            // `None` is the first of `Option`, `Some` the second.
            let (Some(key), Some(counter)) = (narrow(0), narrow(1)) else {
                return Some(Ok(super::super::super::variant(0, Vec::new())));
            };
            let four = |x: Vec<u32>| x.try_into().expect("four words");
            let out = Philox4x32::generate_at([key[0], key[1]], four(counter));
            let out: Vec<u64> = out.map(u64::from).to_vec();
            out.held().map(|out| holding(1, out))
        }
        Prim::Threefry => Threefry4x64::generate_at(word(0), word(1)).to_vec().held(),
        Prim::ThreefryF64 => {
            let out = Threefry4x64::generate_at(word(0), word(1));
            let part = |w: u64| ((w >> 11) as f64) / 9_007_199_254_740_992.0;
            out.map(part).to_vec().held()
        }
        _ => return tensor::call(prim, args),
    })
}
