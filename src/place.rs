//! Vectors that two loops share, and that they touch at one place per turn.
//!
//! `for i … do y[i] := f x[i]` and then `for i … do y[i] := g y[i]` may be one
//! loop, though the second waits for the first: what it needs from it is made
//! in the same turn. The place may be `r * n + i` as well, or any other that
//! is further on in each turn. `lean/Ruchy/Place.lean` has the proof, and
//! Lean finds again what is found here, so a mistake is no wrong "proven".

use crate::ast::BinOp;
use crate::ir::{Op, Reg};
use crate::regs::{RegMap, RegSet};
use crate::rewrite::{leaves, names, writes, Src};
use crate::rust::inner;
use std::collections::HashSet;

/// Whether a loop over `c` up to `b` with the turns `x`, and one from `from`
/// up to `end` with the turns `y`, may be one: `Ruchy.fusable`.
pub(crate) fn fusable([c, b]: [Reg; 2], x: &[Op], [from, end]: [Reg; 2], y: &[Op]) -> bool {
    let shared = shared(x, y);
    let place = spot(&shared, &mut Facts::default(), x).unwrap_or(Src::Reg(c));
    // Both run over the numbers that the bounds give before the first one.
    let good = |ops: &[Op], bounds: &[Reg]| {
        let mut wrote = HashSet::default();
        writes(ops, &mut wrote);
        !leaves(ops, 0)
            && !wrote.contains(&c)
            && !bounds.iter().any(|r| *r == c || wrote.contains(r))
            && placed(&shared, &place, Facts::default(), ops)
            && !wrote.iter().any(|r| *r != c && place.uses(*r))
    };
    !shared.contains(&c) && grows(&place, c) && good(x, &[b, from, end]) && good(y, &[b, end])
}

/// What one of them writes and the other names.
fn shared(x: &[Op], y: &[Op]) -> RegSet {
    let mut all = HashSet::default();
    for (a, b) in [(x, y), (y, x)] {
        let mut wrote = HashSet::default();
        writes(a, &mut wrote);
        names(b, &mut |r| {
            if wrote.contains(&r) {
                all.insert(r);
            }
        });
    }
    all
}

/// Whether the number is more in a later turn over `c`: `Ruchy.Src.grows`.
fn grows(place: &Src, c: Reg) -> bool {
    match place {
        Src::Reg(r) => *r == c,
        Src::Bin(BinOp::Add, a, b) => grows(a, c) && !b.uses(c) || !a.uses(c) && grows(b, c),
        Src::Bin(BinOp::Sub, a, b) => grows(a, c) && !b.uses(c),
        _ => false,
    }
}

/// What registers hold, made from what they held when the turn started. One
/// that is not here holds what it held then: `Ruchy.Facts`.
#[derive(Clone, Default)]
struct Facts(RegMap<Option<Src>>);

impl Facts {
    fn get(&self, r: Reg) -> Option<Src> {
        self.0.get(&r).cloned().unwrap_or(Some(Src::Reg(r)))
    }

    /// `Ruchy.Facts.after`.
    fn after(&mut self, op: &Op) {
        let mut wrote = HashSet::default();
        writes(std::slice::from_ref(op), &mut wrote);
        let new = |r: Reg| Src::Reg(r).over(op)?.subst(&|r| self.get(r));
        let new: Vec<_> = wrote.into_iter().map(|r| (r, new(r))).collect();
        self.0.extend(new);
    }

    /// What is still so in each turn of the loop `op`: `Ruchy.Facts.only`.
    fn inside(&self, op: &Op) -> Facts {
        let mut wrote = HashSet::default();
        writes(std::slice::from_ref(op), &mut wrote);
        let mut here = self.clone();
        here.0.extend(wrote.into_iter().map(|r| (r, None)));
        here
    }
}

/// The first place in a vector of `shared` that `ops` touch: `Ruchy.spotAll`.
fn spot(shared: &RegSet, facts: &mut Facts, ops: &[Op]) -> Option<Src> {
    ops.iter().find_map(|op| {
        let found = match op {
            Op::Index(_, a, i) | Op::SetIndex(a, _, i, _) if shared.contains(a) => facts.get(*i),
            _ => (inner(op).into_iter()).find_map(|ops| spot(shared, &mut facts.clone(), ops)),
        };
        facts.after(op);
        found
    })
}

/// Whether `ops` touch the vectors of `shared` only at `place`:
/// `Ruchy.placedAll`.
fn placed(shared: &RegSet, place: &Src, mut facts: Facts, ops: &[Op]) -> bool {
    ops.iter().all(|op| {
        let good = one(shared, place, &facts, op);
        facts.after(op);
        good
    })
}

/// The same for one operation: `Ruchy.Op.placed`.
fn one(shared: &RegSet, place: &Src, facts: &Facts, op: &Op) -> bool {
    let free = |r: &Reg| !shared.contains(r);
    let at = |i: &Reg| facts.get(*i).as_ref() == Some(place);
    let list = |ops: &[Op]| placed(shared, place, facts.clone(), ops);
    let turn = |ops: &[Op]| placed(shared, place, facts.inside(op), ops);
    match op {
        Op::Index(d, a, i) => free(d) && free(i) && (free(a) || at(i)),
        Op::SetIndex(d, a, i, v) => free(i) && free(v) && (free(d) && free(a) || d == a && at(i)),
        Op::Len(d, _) => free(d),
        Op::If(c, yes, no) => free(c) && list(yes) && list(no),
        Op::Block(ops) => list(ops),
        Op::Loop(ops) => turn(ops),
        Op::For(i, lo, hi, ops) => [i, lo, hi].into_iter().all(free) && turn(ops),
        _ => {
            let (d, read) = crate::verify::parts(op);
            inner(op).is_empty() && d.iter().chain(&read).all(free)
        }
    }
}
