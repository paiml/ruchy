//! Which vectors, tuples and records can be held in a second place, so that a
//! write to one of them has to make a copy first.
//!
//! A register that is not in `held` is the only owner of what it points to, and
//! is written in place. For one in `held`, a tuple or record is copied by every
//! write. A vector has a mark for it: it is set where the second owner is made,
//! and the write copies if it is set. The copy has no mark.

use crate::ir::{Func, Op, Reg};
use crate::types::Ty;
use std::collections::{BTreeSet, HashMap, HashSet};

pub(super) struct Shared {
    /// Can be held in a second place.
    pub(super) held: HashSet<Reg>,
    /// Read more than once, or in a loop: still in use when it is stored.
    again: HashSet<Reg>,
    /// Written in place if they may be.
    written: HashSet<Reg>,
}

/// The value that a built-in holds on to, or can give back as it is.
fn kept_by<'a>(name: &str, args: &'a [Reg]) -> &'a [Reg] {
    match name {
        // A function, the first value and a vector.
        "fold" => args.get(1..2).unwrap_or_default(),
        "fill" => args.get(1..).unwrap_or_default(),
        _ => &[],
    }
}

/// The registers whose values `op` puts in a second place, but for a move.
fn stored(op: &Op) -> &[Reg] {
    match op {
        Op::Call(_, _, args)
        | Op::CallReg(_, _, args)
        | Op::Closure(_, _, args)
        | Op::Tuple(_, args)
        | Op::Record(_, args)
        | Op::Variant(_, _, args)
        | Op::List(_, args) => args,
        Op::SetField(_, _, _, v) | Op::SetIndex(_, _, _, v) => std::slice::from_ref(v),
        Op::Prim(_, name, args) => kept_by(name, args),
        _ => &[],
    }
}

/// The register that gets a value which another place can still hold.
/// `results`: the functions that can return one.
fn taken(op: &Op, results: &BTreeSet<&str>) -> Option<Reg> {
    match op {
        Op::Get(d, ..) | Op::Payload(d, ..) | Op::Index(d, ..) | Op::CallReg(d, ..) => Some(*d),
        Op::Call(d, name, _) if results.contains(name.as_str()) => Some(*d),
        Op::Prim(d, name, _) if name == "fold" => Some(*d),
        _ => None,
    }
}

fn count(ops: &[Op], weight: u32, reads: &mut HashMap<Reg, u32>) {
    for op in ops {
        if !matches!(op, Op::Move(d, a) if d == a) {
            for r in crate::verify::parts(op).1 {
                *reads.entry(r).or_insert(0) += weight;
            }
        }
        let weight = match op {
            Op::Loop(_) | Op::For(..) => 2,
            _ => weight,
        };
        for list in crate::rust::inner(op) {
            count(list, weight, reads);
        }
    }
}

impl Shared {
    fn walk(&mut self, ops: &[Op], results: &BTreeSet<&str>, points: &dyn Fn(Reg) -> bool) {
        for op in ops {
            if let Op::Move(d, a) = op {
                let twice = self.held.contains(a) || self.again.contains(a);
                if d != a && points(*a) && twice {
                    self.held.extend([*a, *d]);
                }
            }
            if let Op::SetIndex(d, a, ..) | Op::SetField(d, a, ..) = op {
                if d == a {
                    self.written.insert(*a);
                }
            }
            let both = stored(op).iter().copied().chain(taken(op, results));
            self.held.extend(both.filter(|r| points(*r)));
            for list in crate::rust::inner(op) {
                self.walk(list, results, points);
            }
        }
    }

    pub(super) fn of(f: &Func, results: &BTreeSet<&str>) -> Shared {
        let points = |r: Reg| {
            let t = f.regs.get(r as usize);
            matches!(t, Some(Ty::Vec(..) | Ty::Tuple(_) | Ty::Named(..)))
        };
        let mut reads = HashMap::new();
        count(&f.body, 1, &mut reads);
        let again = reads.into_iter().filter(|(_, n)| *n > 1).map(|(r, _)| r);
        let mut shared = Shared {
            held: f.params.iter().copied().filter(|p| points(*p)).collect(),
            again: again.collect(),
            written: HashSet::new(),
        };
        shared.walk(&f.body, results, &points);
        shared
    }

    /// Whether one of them can be written in place.
    pub(super) fn written(&self, regs: &[Reg]) -> bool {
        regs.iter().any(|r| self.written.contains(r))
    }

    /// The registers to mark before `op`.
    pub(super) fn before<'a>(&'a self, op: &'a Op) -> impl Iterator<Item = Reg> + 'a {
        let all = matches!(op, Op::Call(..) | Op::CallReg(..));
        // What a `fun` uses is copied if it is written again: see `keep`.
        let stored = match op {
            Op::Closure(..) => &[],
            _ => stored(op),
        };
        let stored = stored.iter().copied();
        stored.filter(move |r| all || self.again.contains(r))
    }

    /// The register to mark after `op`, if it is written without a move.
    pub(super) fn after(&self, op: &Op, results: &BTreeSet<&str>) -> Option<Reg> {
        taken(op, results).filter(|d| self.written.contains(d))
    }
}

/// The functions that can return a value which another place still holds, such
/// as a parameter or a part of one.
pub(super) fn results<'a>(fns: &[&'a Func]) -> BTreeSet<&'a str> {
    fn returns(ops: &[Op], held: &HashSet<Reg>) -> bool {
        ops.iter().any(|op| {
            matches!(op, Op::Ret(a) if held.contains(a))
                || (crate::rust::inner(op).into_iter()).any(|list| returns(list, held))
        })
    }
    let mut found = BTreeSet::new();
    loop {
        let before = found.len();
        for f in fns {
            if !found.contains(f.name.as_str()) && returns(&f.body, &Shared::of(f, &found).held) {
                found.insert(f.name.as_str());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}
