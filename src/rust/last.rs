//! Values that nothing reads again go on without a copy.
//!
//! `b := sweep a b` gives `sweep` the vector in `b`, and `b` gets another
//! one. So nothing reads the old one again, and the Rust hands it over:
//! `sweep` is its only owner and writes into it, where otherwise it would
//! first copy the whole vector. The same holds for `y := o`, and for the
//! value a function returns.
//!
//! Whether a register is read again is asked for each way the program can go
//! on, so also for the next turn of a loop. If the answer were wrong the Rust
//! would not compile: a value used after it is taken is an error to `rustc`.

use super::fusion::FusionPlan;
use super::{alias, copied, inner, reg_ty, Emit, R};
use crate::ir::{Func, Op, Reg};
use crate::regs::RegSet;
use crate::verify::parts;
use std::collections::HashSet;

/// The operations that read a register for the last time, with it.
pub(super) type Last = HashSet<(*const Op, Reg)>;

type Live = RegSet;

struct Walk<'a> {
    f: &'a Func,
    /// Registers that are read where this does not see it.
    kept: Live,
    /// What the contracts read when the function has returned.
    end: Live,
    /// What is read after each block and loop around the operation.
    exits: Vec<Live>,
    /// Not while the turns of a loop are gone through to see what they read.
    found: Option<Last>,
}

/// The last reads of `f`. The vectors in `again` are filled once more when
/// they get a new value. A `map` that is part of a later loop reads its vector
/// there, not where it stands.
pub(super) fn find(f: &Func, again: &RegSet, plan: &FusionPlan) -> Last {
    fn reads(ops: &[Op], out: &mut Live) {
        for op in ops {
            out.extend(parts(op).1);
            inner(op).into_iter().for_each(|ops| reads(ops, out));
        }
    }
    let mut end = Live::default();
    for c in &f.ensures {
        reads(&c.ops, &mut end);
    }
    let late = plan.fused_maps.values().map(|(_, xs)| *xs);
    let kept = again.iter().copied().chain(late).collect();
    let mut walk = Walk {
        f,
        kept,
        end,
        exits: Vec::new(),
        found: Some(Last::new()),
    };
    walk.list(&f.body, Live::default());
    walk.found.unwrap_or_default()
}

impl Walk<'_> {
    /// A value with an owner, which a copy would give a second one.
    fn owned(&self, r: Reg) -> bool {
        !self.kept.contains(&r) && reg_ty(self.f, r).is_ok_and(|t| !copied(t))
    }

    /// What may be read from the start of `ops` on, if `after` may be read
    /// from their end on.
    fn list(&mut self, ops: &[Op], after: Live) -> Live {
        ops.iter().rev().fold(after, |after, op| self.op(op, after))
    }

    fn op(&mut self, op: &Op, after: Live) -> Live {
        match op {
            Op::Break(n) => {
                let to = self.exits.len().checked_sub(1 + *n as usize);
                to.and_then(|k| self.exits.get(k)).cloned().unwrap_or(after)
            }
            Op::Ret(r) => self.reads(op, &[*r], self.end.clone()),
            Op::If(_, then, other) => {
                let mut live = self.list(then, after.clone());
                live.extend(self.list(other, after));
                live
            }
            Op::Block(ops) => {
                self.exits.push(after.clone());
                let live = self.list(ops, after);
                self.exits.pop();
                live
            }
            Op::Loop(ops) | Op::For(_, _, _, ops) => {
                let ends = matches!(op, Op::For(..));
                let mut live = if ends { after.clone() } else { Live::default() };
                self.exits.push(after);
                let found = self.found.take();
                loop {
                    let turn = self.list(ops, live.clone());
                    if turn.is_subset(&live) {
                        break;
                    }
                    live.extend(turn);
                }
                self.found = found;
                if self.found.is_some() {
                    self.list(ops, live.clone());
                }
                self.exits.pop();
                // A loop may be a closure, and none can hold a register that
                // is given away before, even if it writes that first.
                alias::writes(std::slice::from_ref(op), &mut live);
                live
            }
            _ => {
                let (to, read) = parts(op);
                let mut live = after;
                if let Some(to) = to {
                    live.remove(&to);
                }
                self.reads(op, &read, live)
            }
        }
    }

    /// What may be read from `op` on, which reads `regs`, if `live` may be
    /// read later.
    fn reads(&mut self, op: &Op, regs: &[Reg], mut live: Live) -> Live {
        let regs: Vec<Reg> = regs.iter().copied().filter(|r| self.owned(*r)).collect();
        if let Some(found) = &mut self.found {
            let once = |r: &&Reg| regs.iter().filter(|x| x == r).count() == 1;
            let last = regs.iter().filter(|r| !live.contains(r)).filter(once);
            found.extend(last.map(|r| (std::ptr::from_ref(op), *r)));
        }
        live.extend(regs);
        live
    }
}

impl Emit<'_> {
    /// The value of `r` for `op` to own: the value itself if this is the last
    /// read of it. A loop that holds vectors may be a closure, which cannot
    /// give away what is outside.
    pub(super) fn given(&self, f: &Func, op: &Op, r: Reg) -> R<String> {
        if self.held.is_empty() && self.last.contains(&(std::ptr::from_ref(op), r)) {
            return Ok(format!("r{r}"));
        }
        own(f, &self.taken, r)
    }
}

/// The value of a register, to own: the value itself where the read is
/// the one in [`taken`], and a copy elsewhere.
pub(super) fn own(f: &Func, taken: &RegSet, r: Reg) -> R<String> {
    if taken.contains(&r) {
        return Ok(format!("r{r}"));
    }
    read(f, r)
}

/// A copy of the element at `place`, for the register `d`.
pub(super) fn element(f: &Func, d: Reg, place: String) -> R<String> {
    let copy = if copied(reg_ty(f, d)?) {
        ""
    } else {
        ".clone()"
    };
    Ok(place + copy)
}

/// A copy of the value of a register.
pub(super) fn read(f: &Func, r: Reg) -> R<String> {
    Ok(if copied(reg_ty(f, r)?) {
        format!("r{r}")
    } else {
        format!("r{r}.clone()")
    })
}
