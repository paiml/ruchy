//! Tells `rustc` that the vectors of a loop do not overlap.
//!
//! Two vectors a loop holds as slices never share memory when one of them
//! is written: `Rc::make_mut` made that one the only owner. As plain
//! variables the slices do not carry that to LLVM, which then reloads
//! after each write and does not vectorize. As parameters they do, so a
//! loop that uses two or more is written as a closure called where it
//! stands. That is the outermost loop for which each vector it writes is
//! written by every loop in it that uses it: see [`steady`]. The
//! registers the loop shares with the rest of the function stay outside:
//! see [`locals`].

use super::inner;
use crate::ir::{Func, Op, Reg};
use crate::regs::RegSet;
use std::collections::HashSet;

/// Adds to `all` how many places in `ops` name each register, read or
/// written.
pub(crate) fn count(ops: &[Op], all: &mut [u32]) {
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        let var = match op {
            Op::For(var, ..) => Some(*var),
            _ => None,
        };
        for r in read.into_iter().chain(dst).chain(var) {
            if let Some(n) = all.get_mut(r as usize) {
                *n += 1;
            }
        }
        for ops in inner(op) {
            count(ops, all);
        }
    }
}

/// How many places in a function name each register.
pub(crate) fn named(f: &Func) -> Vec<u32> {
    let mut all = vec![0; f.regs.len()];
    count(&f.body, &mut all);
    for c in f.requires.iter().chain(&f.ensures) {
        count(&c.ops, &mut all);
    }
    let holds = f.requires.iter().chain(&f.ensures).map(|c| c.holds);
    for r in holds.chain(f.params.iter().copied()).chain(f.result) {
        if let Some(n) = all.get_mut(r as usize) {
            *n += 1;
        }
    }
    all
}

/// Adds the registers `ops` writes to `out`.
pub(super) fn writes(ops: &[Op], out: &mut RegSet) {
    for op in ops {
        out.extend(crate::verify::parts(op).0);
        if let Op::For(var, ..) = op {
            out.insert(*var);
        }
        for ops in inner(op) {
            writes(ops, out);
        }
    }
}

/// Whether `ops`, inside `depth` things a `break` can leave, can go
/// anywhere but to their end or to a fault.
fn leaves(ops: &[Op], depth: u32) -> bool {
    ops.iter().any(|op| match op {
        Op::Ret(_) => true,
        Op::Break(n) => *n >= depth,
        Op::If(_, then, other) => leaves(then, depth) || leaves(other, depth),
        Op::Block(ops) | Op::Loop(ops) | Op::For(_, _, _, ops) => leaves(ops, depth + 1),
        _ => false,
    })
}

/// Whether every loop in `ops` that uses a vector of `all` that is
/// written also writes it. If one only reads it, that loop is better a
/// closure of its own, which takes the vector as read-only.
pub(super) fn steady(f: &Func, ops: &[Op], all: &[(Reg, bool)]) -> bool {
    (ops.iter()).all(|op| {
        let here = match op {
            Op::Loop(ops) | Op::For(_, _, _, ops) => super::held(f, ops),
            _ => Vec::new(),
        };
        (here.iter()).all(|(r, written)| *written || !all.contains(&(*r, true)))
            && inner(op).into_iter().all(|ops| steady(f, ops, all))
    })
}

/// The registers to declare inside the closure for the loop `op`, or
/// `None` if the loop has to stay as it is. Only a register no other
/// part of the function names belongs to the loop: declaring any other
/// there would lose what the loop writes to it. One that is named
/// elsewhere too must have a value already (`known`), as a closure
/// cannot give a variable its first one, and must not have it `taken`
/// inside, as an outer loop could not hand it over twice.
pub(super) fn locals(
    op: &Op,
    named: &[u32],
    known: &[Reg],
    taken: &RegSet,
    held: &[Reg],
) -> Option<Vec<Reg>> {
    let op = std::slice::from_ref(op);
    if leaves(op, 0) {
        return None;
    }
    let mut here = vec![0; named.len()];
    count(op, &mut here);
    let mut reads = vec![0; named.len()];
    super::count(op, &mut reads);
    let mut wrote = HashSet::default();
    writes(op, &mut wrote);
    let mut own = Vec::new();
    for r in wrote.into_iter().filter(|r| !held.contains(r)) {
        if here.get(r as usize) == named.get(r as usize) {
            own.push(r);
        } else if !known.contains(&r) || (taken.contains(&r) && reads.get(r as usize) != Some(&0)) {
            return None;
        }
    }
    own.sort();
    Some(own)
}

/// Leaves out of `taken` what a loop writes and does not read. The one read
/// is before the loop or after it, and before it the value must stay: the
/// loop may be a closure, which cannot hold a register that is given away.
pub(super) fn outside(ops: &[Op], taken: &mut RegSet) {
    for op in ops {
        if matches!(op, Op::Loop(_) | Op::For(..)) {
            let op = std::slice::from_ref(op);
            let mut wrote = HashSet::default();
            writes(op, &mut wrote);
            let most = wrote.iter().max().map_or(0, |r| *r as usize + 1);
            let mut reads = vec![0; most];
            super::count(op, &mut reads);
            wrote.retain(|r| reads[*r as usize] == 0);
            taken.retain(|r| !wrote.contains(r));
        }
        inner(op).into_iter().for_each(|ops| outside(ops, taken));
    }
}

#[cfg(test)]
mod tests {
    use super::locals;
    use crate::ir::{Op, Reg};
    use crate::regs::RegSet;

    /// The locals of `for r0 in r1..r2` around `body`, in a function of
    /// eight registers that names each in `outside` once more.
    fn own(body: Vec<Op>, outside: &[Reg], known: &[Reg]) -> Option<Vec<Reg>> {
        let op = Op::For(0, 1, 2, body);
        let mut named = vec![0; 8];
        super::count(std::slice::from_ref(&op), &mut named);
        for r in outside {
            named[*r as usize] += 1;
        }
        locals(&op, &named, known, &RegSet::from_iter([4]), &[7])
    }

    #[test]
    fn a_register_only_the_loop_names_is_its_own() {
        let body = vec![Op::Index(3, 7, 0), Op::Move(4, 3)];
        assert_eq!(own(body, &[1, 2, 7], &[1, 2]), Some(vec![0, 3, 4]));
    }

    #[test]
    fn a_register_named_outside_needs_a_value_first() {
        let body = || vec![Op::Move(4, 0)];
        // Register 4 is `taken`, but not by the loop: it stays outside.
        assert_eq!(own(body(), &[4], &[4]), Some(vec![0]));
        assert_eq!(own(body(), &[4], &[]), None);
        let takes = vec![Op::Move(4, 0), Op::Move(5, 4)];
        assert_eq!(own(takes, &[4], &[4]), None);
    }

    #[test]
    fn a_loop_left_for_somewhere_else_has_no_closure() {
        assert_eq!(own(vec![Op::Ret(3)], &[], &[]), None);
        assert_eq!(own(vec![Op::Break(1)], &[], &[]), None);
        assert_eq!(own(vec![Op::Break(0)], &[], &[]), Some(vec![0]));
        let deep = |n| vec![Op::If(3, vec![Op::Loop(vec![Op::Break(n)])], vec![])];
        assert_eq!(own(deep(1), &[], &[]), Some(vec![0]));
        assert_eq!(own(deep(2), &[], &[]), None);
    }
}
