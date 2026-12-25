//! An `if` that only chooses a number.
//!
//! A processor guesses a jump before it knows the condition, and one about
//! data is often guessed wrong. So where the condition comes from an element
//! of a vector, and both sides are little arithmetic that cannot fault, the
//! Rust does both sides and then chooses. Other conditions, such as those
//! on the turn of a loop, are guessed well and stay as they are.
//!
//! `if a >= b then a - b else 0` is `a.saturating_sub(b)` whatever `a` and
//! `b` are: that is two instructions, and no jump.

use super::sums::Sums;
use super::{alias, copied, inner, reg_ty, Emit};
use crate::ast::BinOp;
use crate::ir::{Const, Func, Op, Reg};
use crate::regs::RegSet;
use crate::types::Ty;
use std::collections::HashSet;

/// The most arithmetic that is done for nothing.
const MOST: usize = 4;

/// The registers of `f` whose value comes from an element of a vector.
pub(super) fn data(f: &Func) -> RegSet {
    let mut data = HashSet::default();
    loop {
        let before = data.len();
        read(&f.body, &mut data);
        if data.len() == before {
            return data;
        }
    }
}

fn read(ops: &[Op], data: &mut RegSet) {
    for op in ops {
        let (dst, from) = crate::verify::parts(op);
        let numbers = matches!(
            op,
            Op::Move(..) | Op::Bin(..) | Op::Un(..) | Op::Prim(..) | Op::Get(..)
        );
        if matches!(op, Op::Index(..)) || numbers && from.iter().any(|r| data.contains(r)) {
            data.extend(dst);
        }
        inner(op).into_iter().for_each(|ops| read(ops, data));
    }
}

/// Whether only the last step of `side` writes `d`, and nothing outside
/// `side` names what it writes before. The other side of the `if`, done
/// before or after this one, then finds every register as it was.
fn own(side: &[Op], d: Reg, named: &[u32]) -> bool {
    let mut here = vec![0; named.len()];
    alias::count(side, &mut here);
    let mut made = HashSet::default();
    let before = side.split_last().map_or(side, |(_, before)| before);
    alias::writes(before, &mut made);
    (made.into_iter()).all(|r| r != d && here.get(r as usize) == named.get(r as usize))
}

impl<'m> Emit<'m> {
    /// Whether `op` can be done where the program does not do it: it is
    /// arithmetic on numbers that cannot fault.
    fn idle(&self, f: &Func, op: &Op) -> bool {
        let is = |r: &Reg, types: &[Ty]| reg_ty(f, *r).is_ok_and(|ty| types.contains(ty));
        let proven = self.proofs.contains_key(&std::ptr::from_ref(op));
        match op {
            Op::Const(d, _) | Op::Move(d, _) => reg_ty(f, *d).is_ok_and(copied),
            Op::Bin(_, BinOp::Add | BinOp::Sub | BinOp::Mul, a, _) => {
                is(a, &[Ty::F64, Ty::F32])
                    || is(a, &[Ty::Int, Ty::Nat]) && proven && self.schedule.use_wrapping_arith()
            }
            Op::Prim(_, name, _) => {
                ["wrapping_add", "wrapping_sub", "wrapping_mul"].contains(&name.as_str())
            }
            _ => false,
        }
    }

    /// Writes the `if` that `op` is as a choice between two numbers that are
    /// both there, and says so. Writes nothing for any other `op`.
    pub(super) fn choice(&mut self, f: &'m Func, op: &'m Op, depth: usize) -> super::R<bool> {
        let Op::If(c, yes, no) = op else {
            return Ok(false);
        };
        let (Some((Op::Move(d, x), then)), Some((Op::Move(e, y), other))) =
            (yes.split_last(), no.split_last())
        else {
            return Ok(false);
        };
        let sides = || then.iter().chain(other);
        let work = |op: &&Op| matches!(op, Op::Bin(..) | Op::Prim(..));
        let work = sides().filter(work).count();
        let good = d == e
            && self.data.contains(c)
            && reg_ty(f, *d).is_ok_and(copied)
            && work <= MOST
            && sides().all(|op| self.idle(f, op))
            && own(yes, *d, &self.named)
            && own(no, *d, &self.named);
        if good {
            for op in sides() {
                self.op(f, op, depth)?;
            }
            self.line(depth, &format!("r{d} = choose(r{c}, r{x}, r{y});"));
        }
        Ok(good)
    }
}

/// What one side of an `if` gives.
enum Gives {
    Zero,
    /// The first less the second.
    Less(Reg, Reg),
}

/// The register a side of an `if` sets, and to what, where it does nothing
/// else.
fn side(ops: &[Op]) -> Option<(Reg, Gives)> {
    let (Op::Move(d, last), before) = ops.split_last()? else {
        return None;
    };
    let (value, consts) = before.split_last()?;
    let plain = |op: &Op| matches!(op, Op::Const(_, Const::Nat(_)));
    let gives = match value {
        Op::Const(z, Const::Nat(0)) if z == last && consts.is_empty() => Gives::Zero,
        Op::Bin(t, BinOp::Sub, p, q) if t == last && consts.iter().all(plain) => {
            Gives::Less(*p, *q)
        }
        _ => return None,
    };
    Some((*d, gives))
}

/// `[d, a, b]` where the first two of `ops` do nothing but set `d` to
/// `a - b`, or to 0 where `b` is more than `a`. `named` holds how many
/// places in `f` name each register. That the difference needs no check is
/// `difference_stops_at_zero` in `lean/prelude_proofs.lean`.
pub(super) fn cut(f: &Func, ops: &[Op], named: &[u32], sums: &Sums) -> Option<[Reg; 3]> {
    let [Op::Bin(c, kind, x, y), Op::If(on, then, other), ..] = ops else {
        return None;
    };
    let ([d, e], [(a, b), (p, q)]) = match (side(then)?, side(other)?) {
        ((d, Gives::Less(p, q)), (e, Gives::Zero)) => ([d, e], [(*x, *y), (p, q)]),
        ((d, Gives::Zero), (e, Gives::Less(p, q))) => ([d, e], [(*y, *x), (p, q)]),
        _ => return None,
    };
    // Where the side with the difference is taken, `a` is no less than `b`.
    let (a, b) = match kind {
        BinOp::Ge | BinOp::Gt => (a, b),
        BinOp::Le | BinOp::Lt => (b, a),
        _ => return None,
    };
    let nat = |r: &Reg| matches!(f.regs.get(*r as usize), Some(Ty::Nat));
    // The same register, or the same number written out again.
    let same = |r: Reg, s: Reg| r == s || sums.number(r).is_some_and(|n| sums.number(s) == Some(n));
    let fits = d == e && on == c && [a, b, d].iter().all(nat) && same(a, p) && same(b, q);
    // The condition is not written, and no number of either side.
    let unread = named.get(*c as usize) == Some(&2);
    let alone = unread && own(then, d, named) && own(other, d, named);
    (fits && alone).then_some([d, a, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of a function where nothing but `ops` names a register.
    fn named(ops: &[Op]) -> Vec<u32> {
        let mut all = vec![0; 10];
        alias::count(ops, &mut all);
        all
    }

    #[test]
    fn a_side_keeps_to_registers_of_its_own() {
        let add = |d, a, b| Op::Bin(d, BinOp::Add, a, b);
        let side = [add(5, 1, 2), add(6, 5, 1), Op::Move(4, 6)];
        assert!(own(&side, 4, &named(&side)));
        assert!(own(&[Op::Move(4, 1)], 4, &[0; 10]) && own(&[], 4, &[0; 10]));
        // A step before the last writes what the `if` sets: the other side
        // may read it.
        let early = [Op::Move(4, 1), add(5, 4, 2), Op::Move(4, 5)];
        assert!(!own(&early, 4, &named(&early)));
        // Something else names a register of the side, read or written.
        for r in [5, 6] {
            let mut all = named(&side);
            all[r] += 1;
            assert!(!own(&side, 4, &all));
        }
    }
}
