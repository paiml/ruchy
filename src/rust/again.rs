//! Vectors a loop makes at each turn keep their memory.
//!
//! `let mut a := zeros 64` in a loop frees the vector of the turn before and
//! asks for the same memory again. So where a loop gives a register a new
//! vector of `zeros` or `fill`, the Rust looks whether the one it has is of
//! the size asked for and has no other owner, and if so fills it. Otherwise
//! it makes one, as it does everywhere else, and so it does for 16,384
//! zeros or more, which the system has ready. Whether this happens does not
//! show in any result: the elements are the same, and a vector with another
//! owner is left alone. The program asks for less memory, so it may go on
//! where it would have run out.

use super::{bare, inner, reg_ty};
use crate::ir::{Func, Op, Reg};
use crate::types::Ty;
use std::collections::HashSet;

/// The register that the first two operations of `ops` give a new vector,
/// the built-in that makes it, and what that is given.
pub(super) fn made<'a>(ops: &'a [Op], taken: &HashSet<Reg>) -> Option<(Reg, &'a str, &'a [Reg])> {
    match ops {
        [Op::Prim(new, name, args), Op::Move(v, a), ..]
            if new == a && taken.contains(a) && matches!(name.as_str(), "zeros" | "fill") =>
        {
            Some((*v, name, args))
        }
        _ => None,
    }
}

/// The registers of `f` that have their vectors filled again. `taken` are
/// those whose one read takes the value: such a one has nothing to fill.
pub(super) fn again(f: &Func, taken: &HashSet<Reg>) -> HashSet<Reg> {
    let mut found = HashSet::new();
    looped(&f.body, false, taken, &mut found);
    let vector = |r: &Reg| matches!(reg_ty(f, *r).map(bare), Ok(Ty::Vec(..)));
    found.retain(|r| vector(r) && !taken.contains(r) && !f.params.contains(r));
    found
}

fn looped(ops: &[Op], inside: bool, taken: &HashSet<Reg>, found: &mut HashSet<Reg>) {
    for (at, op) in ops.iter().enumerate() {
        if inside {
            found.extend(made(&ops[at..], taken).map(|(v, ..)| v));
        }
        let inside = inside || matches!(op, Op::Loop(_) | Op::For(..));
        for ops in inner(op) {
            looped(ops, inside, taken, found);
        }
    }
}
