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

#[derive(Default)]
pub(super) struct Shared {
    /// Can be held in a second place.
    pub(super) held: HashSet<Reg>,
    /// Read more than once, or in a loop.
    again: HashSet<Reg>,
    /// The last read is the only move from it, and in no loop: the value goes
    /// on under another name and gets no second owner.
    moved: HashSet<Reg>,
    /// Written in place if they may be.
    written: HashSet<Reg>,
    /// Tuples and records that are written and get their value in no loop. Each
    /// gets a copy for itself with a value that is held elsewhere.
    own: HashSet<Reg>,
    /// Their value comes from a place that keeps it, and has no mark for that.
    parts: HashSet<Reg>,
    params: HashSet<Reg>,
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

/// What `Shared` needs to know of all operations before it looks at one.
#[derive(Default)]
struct Reads {
    /// How often a register is read. A read in a loop counts twice.
    count: HashMap<Reg, u32>,
    moves: HashMap<Reg, u32>,
    /// Whether the last read is a move in no loop.
    ends: HashMap<Reg, bool>,
    /// Used by a `fun`, which reads the register where it is called.
    captured: HashSet<Reg>,
    written: HashSet<Reg>,
    /// Get a value in a loop that another place can hold.
    looped: HashSet<Reg>,
}

impl Reads {
    fn walk(&mut self, ops: &[Op], looped: bool, results: &BTreeSet<&str>) {
        for op in ops {
            let own = matches!(op, Op::Move(d, a) if d == a);
            for r in crate::verify::parts(op).1.into_iter().filter(|_| !own) {
                *self.count.entry(r).or_insert(0) += if looped { 2 } else { 1 };
                self.ends.insert(r, false);
            }
            let mut to = taken(op, results);
            match op {
                Op::Move(d, a) if d != a => {
                    *self.moves.entry(*a).or_insert(0) += 1;
                    self.ends.insert(*a, !looped);
                    to = Some(*d);
                }
                Op::SetIndex(d, a, ..) | Op::SetField(d, a, ..) if d == a => {
                    self.written.insert(*a);
                }
                Op::Closure(_, _, used) => self.captured.extend(used),
                _ => {}
            }
            self.looped.extend(to.filter(|_| looped));
            let looped = looped || matches!(op, Op::Loop(_) | Op::For(..));
            for list in crate::rust::inner(op) {
                self.walk(list, looped, results);
            }
        }
    }

    fn moved(&self, r: Reg) -> bool {
        self.ends.get(&r) == Some(&true)
            && self.moves.get(&r) == Some(&1)
            && !self.captured.contains(&r)
    }
}

impl Shared {
    /// Whether a move from `a` leaves the value with two owners.
    fn twice(&self, a: Reg) -> bool {
        self.held.contains(&a) || (self.again.contains(&a) && !self.moved.contains(&a))
    }

    fn walk(&mut self, ops: &[Op], results: &BTreeSet<&str>, points: &dyn Fn(Reg) -> bool) {
        for op in ops {
            if let Op::Move(d, a) = op {
                if d != a && points(*a) && self.twice(*a) && !self.own.contains(d) {
                    self.held.extend([*a, *d]);
                }
            }
            let to = taken(op, results).filter(|d| points(*d));
            if !matches!(op, Op::Call(..)) {
                self.parts.extend(to);
            }
            let to = to.filter(|d| !self.own.contains(d));
            let stored = stored(op).iter().copied().filter(|r| points(*r));
            self.held.extend(stored.chain(to));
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
        let vector = |r: Reg| matches!(f.regs.get(r as usize), Some(Ty::Vec(..)));
        // The contracts run in the same registers as the body.
        let parts = || {
            let requires = f.requires.iter().map(|c| &c.ops);
            requires
                .chain([&f.body])
                .chain(f.ensures.iter().map(|c| &c.ops))
        };
        let mut reads = Reads::default();
        parts().for_each(|ops| reads.walk(ops, false, results));
        // The result is returned after an `ensures` has seen it: held twice,
        // as a parameter is.
        let given = f
            .params
            .iter()
            .chain(f.result.iter().filter(|_| !f.ensures.is_empty()));
        let params: HashSet<Reg> = given.copied().filter(|p| points(*p)).collect();
        let own = reads.written.iter().copied();
        let own = own.filter(|r| !vector(*r) && !params.contains(r) && !reads.looped.contains(r));
        let mut shared = Shared {
            own: own.collect(),
            again: (reads.count.iter().filter(|(_, n)| **n > 1).map(|(r, _)| *r)).collect(),
            moved: (reads.moves.keys().copied().filter(|r| reads.moved(*r))).collect(),
            held: params.clone(),
            params,
            written: reads.written,
            parts: HashSet::new(),
        };
        parts().for_each(|ops| shared.walk(ops, results, &points));
        shared
    }

    /// Whether one of them can be written in place.
    pub(super) fn written(&self, regs: &[Reg]) -> bool {
        regs.iter().any(|r| self.written.contains(r))
    }

    /// Whether `d` gets a copy for itself with a value that is held elsewhere.
    pub(super) fn owns(&self, d: Reg) -> bool {
        self.own.contains(&d)
    }

    /// Whether `d` gets a copy of the tuple or record in `a`, not the same one.
    pub(super) fn copies(&self, d: Reg, a: Reg) -> bool {
        self.own.contains(&d) && self.twice(a)
    }

    /// Whether a move from `a` marks the vector. One that a function gave back
    /// has its mark if it needs one: see `returned`.
    pub(super) fn marks(&self, a: Reg) -> bool {
        !self.moved.contains(&a) || self.parts.contains(&a) || self.params.contains(&a)
    }

    /// Whether to mark `a` before the function returns it. A parameter has its
    /// mark from the call.
    pub(super) fn returned(&self, a: Reg) -> bool {
        self.parts.contains(&a)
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

    /// The register that `op` gives a value which another place can hold, if it
    /// is then written: to mark, or to copy.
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
