//! Hash tables with a register as the key.
//!
//! The hash of the standard library is made so that nobody can choose keys
//! that fall into one place. The compiler gives registers their numbers, so
//! theirs can be simple: a tenth of the instructions of `ruchy transpile`
//! were that hash.

use crate::ir::Reg;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

pub(crate) type RegMap<V> = HashMap<Reg, V, BuildHasherDefault<Spread>>;
pub(crate) type RegSet = HashSet<Reg, BuildHasherDefault<Spread>>;

/// Spreads numbers that follow each other over all bits.
#[derive(Default)]
pub(crate) struct Spread(u64);

impl Hasher for Spread {
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u32((*byte).into());
        }
    }

    fn write_u32(&mut self, n: u32) {
        // The golden ratio, as a fraction of 2^64.
        self.0 = (self.0 ^ u64::from(n)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }

    /// The highest bits depend on all of the number; a table takes the lowest.
    fn finish(&self) -> u64 {
        self.0.rotate_left(30)
    }
}

#[cfg(test)]
mod tests {
    use super::{RegMap, Spread};
    use std::hash::Hasher;

    #[test]
    fn registers_that_follow_each_other_get_places_apart() {
        for step in [1, 8, 1024, 1 << 20] {
            let places = (0..1024_u32).map(|n| {
                let mut hash = Spread::default();
                hash.write_u32(n * step);
                hash.finish() % 1024
            });
            let used = places.collect::<std::collections::BTreeSet<_>>().len();
            assert!(used > 512, "{used} places with a step of {step}");
        }
    }

    #[test]
    fn a_table_finds_each_register_again() {
        let all: RegMap<u32> = (0..5000).map(|r| (r * 7, r)).collect();
        assert!((0..5000).all(|r| all.get(&(r * 7)) == Some(&r)));
        assert!(!all.contains_key(&1));
    }
}
