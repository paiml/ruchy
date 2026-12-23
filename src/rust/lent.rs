//! Results of built-ins that a program looks into where it gets them.
//!
//! `match cholesky a n` with an arm `Ok l` needs no value of the type
//! `Result`: the Rust asks what the kernel gave. Where the program only
//! reads elements of `l` or its length, or gives it to another such
//! built-in, `l` is a reference to the vector in there. This saves a box for
//! the `Result`, one for the vector, and counting its owners.
//!
//! It is done only if every use of the two registers is one of these. If
//! that were wrong the Rust would not compile, as they have other types.

use super::prims;
use crate::ir::{Func, Op, Reg};
use crate::verify::parts;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Lent {
    /// The registers that hold what a kernel gave.
    pub results: HashSet<Reg>,
    /// The registers that hold a reference to the vector in one of these.
    pub vectors: HashSet<Reg>,
}

#[derive(Default)]
struct Seen {
    /// How many places write each register.
    wrote: HashMap<Reg, u32>,
    /// The registers that such a built-in writes.
    given: HashSet<Reg>,
    /// Each vector that is taken out of a result, and that result.
    out: Vec<(Reg, Reg)>,
    /// The registers with a use a result, or a vector in one, cannot have.
    other: HashSet<Reg>,
}

impl Seen {
    fn walk(&mut self, ops: &[Op]) {
        for op in ops {
            let (dst, mut read) = parts(op);
            if let Some(r) = dst {
                *self.wrote.entry(r).or_default() += 1;
            }
            match op {
                Op::Prim(d, name, args) => {
                    if let Some(lent) = prims::lends(name) {
                        self.given.insert(*d);
                        read.retain(|r| !lent.iter().any(|k| args.get(*k) == Some(r)));
                    }
                }
                Op::Payload(d, a, v, _) => {
                    if *v == 0 {
                        self.out.push((*d, *a));
                    }
                    read.clear();
                }
                Op::IsVariant(..) | Op::Len(..) => read.clear(),
                Op::Index(_, a, _) => read.retain(|r| r != a),
                _ => {}
            }
            self.other.extend(read);
            for ops in super::inner(op) {
                self.walk(ops);
            }
        }
    }
}

/// The registers of `f` that hold what a kernel gave, or lend from it.
pub(super) fn find(f: &Func) -> Lent {
    let mut seen = Seen::default();
    super::recursion::runs(f).for_each(|ops| seen.walk(ops));
    let fits = |r: &Reg| {
        let once = seen.wrote.get(r) == Some(&1) && !f.params.contains(r);
        once && f.result != Some(*r) && !seen.other.contains(r)
    };
    let of = |result: Reg| seen.out.iter().filter(move |(_, a)| *a == result);
    let results = seen.given.iter().copied();
    let results: HashSet<Reg> = results
        .filter(|r| fits(r) && of(*r).all(|(v, _)| fits(v)))
        .collect();
    let vectors = seen.out.iter().filter(|(_, a)| results.contains(a));
    let vectors = vectors.map(|(v, _)| *v).collect();
    Lent { results, vectors }
}
