//! Runs loops over strips of their vectors.
//!
//! A loop may take several elements at each turn, as `x[h * 8]` to
//! `x[h * 8 + 7]` for each `h` of `0..n`: they are the strip `h` of 8
//! elements. If the strips of all turns are in the vector, which is looked at
//! once before the loop, each turn gets its strip from `as_chunks` as a
//! `&[T; 8]`. Then no place in it needs a check, the arithmetic that gives
//! the place cannot overflow, and LLVM has one counter fewer to keep. If a
//! strip is missing, the loop runs as it always did and faults, if it does,
//! at the turn it always did. Neither copy needs `unsafe`.
//!
//! That a strip is the elements the turn would have read, and that no
//! overflow is left out, is `window_row_in_bounds` with the strip as the row,
//! and `window_part_no_overflow` for what is added to its start, both of
//! `lean/prelude_proofs.lean`. They hold of every program, so this does not
//! wait for `RUCHY_LEAN`.
//!
//! A `while h < n && c do` that adds 1 to `h` as its last step takes the
//! turns of `for h in h..n` until `c` is false, and gets strips in the same
//! way: see `counted`.

use super::window::writes;
use super::{bare, held, inner, reg_ty, Emit, R};
use crate::ast::BinOp;
use crate::ir::{Const, Func, Op, Reg};
use crate::regs::RegMap;
use crate::types::Ty;
use std::collections::HashMap;

/// The most elements of a strip.
const LONG: u64 = 64;

/// The turns of a loop.
struct Turns<'a> {
    var: Reg,
    lo: Reg,
    hi: Reg,
    ops: &'a [Op],
    /// Of a `while`, the comparison that is true at each turn.
    test: Option<&'a Op>,
}

/// A number the loop makes from its variable: `size` times that, and `at`
/// more. Or one that is the same at every turn.
#[derive(Clone, Copy)]
enum Number {
    Fixed(u64),
    Turn,
    Place { size: u64, at: u64 },
}

/// What is seen of the numbers in a loop.
struct Seen<'a> {
    f: &'a Func,
    /// How many places in the loop write each register.
    wrote: RegMap<u32>,
    /// The vectors that may have strips.
    read: Vec<Reg>,
    /// Each read of an element in a strip of a vector: the vector, the size of
    /// the strip and the place in it.
    reads: Vec<(*const Op, Reg, u64, u64)>,
    /// The arithmetic, with the size of the strips its result is in.
    made: Vec<(*const Op, u64)>,
}

/// The strips that each turn of a loop takes.
struct Strips<'a> {
    turns: Turns<'a>,
    /// The vectors, with the size of the strips of each.
    list: Vec<(Reg, u64)>,
    /// Each read of an element: which strip, and the place in it.
    at: Vec<(*const Op, usize, u64)>,
    /// The arithmetic that cannot overflow as the strips are there.
    smooth: Vec<*const Op>,
}

impl Seen<'_> {
    /// The number `op` makes from `known` ones.
    fn number(&self, known: &RegMap<Number>, op: &Op) -> Option<(Reg, Number)> {
        use Number::{Fixed, Place, Turn};
        let (d, number) = match op {
            Op::Const(d, Const::Nat(n)) => (*d, Fixed(*n)),
            Op::Move(d, a) => (*d, *known.get(a)?),
            Op::Bin(d, kind, a, b) => {
                let made = match (kind, *known.get(a)?, *known.get(b)?) {
                    (BinOp::Mul, Turn, Fixed(size)) | (BinOp::Mul, Fixed(size), Turn) => {
                        Place { size, at: 0 }
                    }
                    (BinOp::Add, Place { size, at }, Fixed(more))
                    | (BinOp::Add, Fixed(more), Place { size, at }) => Place {
                        size,
                        at: at.checked_add(more)?,
                    },
                    _ => return None,
                };
                (*d, made)
            }
            _ => return None,
        };
        let inside = match number {
            Place { size, at } => at < size && (2..=LONG).contains(&size),
            _ => true,
        };
        let nat = matches!(reg_ty(self.f, d).map(bare), Ok(Ty::Nat));
        (inside && nat && self.wrote.get(&d) == Some(&1)).then_some((d, number))
    }

    /// Goes through `ops` in order. What a branch finds out holds only in it.
    fn walk(&mut self, ops: &[Op], known: &mut RegMap<Number>) {
        for op in ops {
            let id = std::ptr::from_ref(op);
            if let Op::Index(_, a, i) = op {
                if let (true, Some(Number::Place { size, at })) =
                    (self.read.contains(a), known.get(i).copied())
                {
                    self.reads.push((id, *a, size, at));
                }
            }
            for ops in inner(op) {
                self.walk(ops, &mut known.clone());
            }
            // After this the variable of a `while` is the next one.
            if let (Some(d), _) = crate::verify::parts(op) {
                known.remove(&d);
            }
            if let Some((d, number)) = self.number(known, op) {
                if let (Number::Place { size, .. }, Op::Bin(..)) = (number, op) {
                    self.made.push((id, size));
                }
                known.insert(d, number);
            }
        }
    }
}

/// Whether `ops`, the first in a loop, leave it at once if the register `c`
/// is false.
fn leaves(ops: &[Op], c: Reg) -> bool {
    let mut no = vec![c];
    for op in ops {
        match op {
            Op::Move(d, a) if no.contains(a) => no.push(*d),
            Op::If(a, _, other) if no.contains(a) => match other[..] {
                [] => {}
                [Op::Break(0)] => return true,
                _ => return false,
            },
            _ => return false,
        }
    }
    false
}

/// The turns of a loop that begins with `h < n`, ends if that is false, and
/// as its only write of `h` adds 1 to it at every turn that does not leave
/// the loop. Such a loop goes through `h..n`, or through a part of it.
fn counted(ops: &[Op]) -> Option<Turns<'_>> {
    let [test @ Op::Bin(c, BinOp::Lt, var, hi), rest @ ..] = ops else {
        return None;
    };
    let mut wrote = HashMap::default();
    writes(ops, &mut wrote);
    let once = |r: &Reg| wrote.get(r) == Some(&1);
    // From the last of the three steps to the first.
    let (at, next) = rest.iter().enumerate().find_map(|(at, op)| match op {
        Op::Move(d, next) if d == var => Some((at, next)),
        _ => None,
    })?;
    let (at, one) = rest[..at]
        .iter()
        .enumerate()
        .find_map(|(at, op)| match op {
            Op::Bin(d, BinOp::Add, a, one) | Op::Bin(d, BinOp::Add, one, a)
                if (d, a) == (next, var) =>
            {
                Some((at, one))
            }
            _ => None,
        })?;
    let is_one = |op: &Op| matches!(op, Op::Const(d, Const::Nat(1)) if d == one);
    let steps = rest[..at].iter().any(is_one) && [var, next, one].into_iter().all(once);
    (steps && !wrote.contains_key(hi) && leaves(rest, *c)).then_some(Turns {
        var: *var,
        lo: *var,
        hi: *hi,
        ops,
        test: Some(test),
    })
}

/// The turns of the loop `op`, if it is known which these are and it has no
/// loop in it.
fn turns(op: &Op) -> Option<Turns<'_>> {
    let loops = |op: &Op| matches!(op, Op::Loop(_) | Op::For(..));
    fn any(ops: &[Op], is: &dyn Fn(&Op) -> bool) -> bool {
        (ops.iter()).any(|op| is(op) || inner(op).into_iter().any(|ops| any(ops, is)))
    }
    let turns = match op {
        Op::Loop(ops) => counted(ops)?,
        Op::For(var, lo, hi, ops) => Turns {
            var: *var,
            lo: *lo,
            hi: *hi,
            ops,
            test: None,
        },
        _ => return None,
    };
    (!any(turns.ops, &loops)).then_some(turns)
}

/// The strips the loop `op` of `f` takes: from each vector in `slices` that
/// it only reads, those of which it reads two places or more.
fn find<'a>(f: &Func, slices: &[Reg], op: &'a Op) -> Option<Strips<'a>> {
    let turns = turns(op)?;
    let mut wrote = HashMap::default();
    writes(turns.ops, &mut wrote);
    if turns.test.is_none() && wrote.contains_key(&turns.var) {
        return None;
    }
    let read = held(f, turns.ops).into_iter();
    let read = read.filter(|(r, written)| !written && slices.contains(r));
    let mut seen = Seen {
        f,
        wrote,
        read: read.map(|(r, _)| r).collect(),
        reads: Vec::new(),
        made: Vec::new(),
    };
    seen.walk(
        turns.ops,
        &mut RegMap::from_iter([(turns.var, Number::Turn)]),
    );
    let Seen { reads, made, .. } = seen;
    let mut list = Vec::new();
    for (_, of, size, at) in &reads {
        let other = |(_, a, s, b): &(_, Reg, u64, u64)| (a, s) == (of, size) && b != at;
        if !list.contains(&(*of, *size)) && reads.iter().any(other) {
            list.push((*of, *size));
        }
    }
    let of = |of, size| list.iter().position(|one| *one == (of, size));
    let at = (reads.iter()).filter_map(|(op, a, size, at)| Some((*op, of(*a, *size)?, *at)));
    let taken = |size: &u64| list.iter().any(|(_, s)| s == size);
    let smooth = made.iter().filter(|(_, size)| taken(size));
    let (at, smooth) = (at.collect(), smooth.map(|(op, _)| *op).collect());
    (!list.is_empty()).then_some(Strips {
        turns,
        list,
        at,
        smooth,
    })
}

impl<'m> Emit<'m> {
    /// A loop, written twice if it goes over strips of its vectors.
    pub(super) fn by_strips(&mut self, f: &'m Func, op: &'m Op, depth: usize) -> R<()> {
        let found = (!self.windows.plain).then(|| find(f, &self.held, op));
        let Some(strips) = found.flatten() else {
            return self.turns(f, op, depth, 0);
        };
        let Turns {
            var, lo, hi, ops, ..
        } = strips.turns;
        let before = self.windows.clone();
        let test = strips.turns.test.map(std::ptr::from_ref);
        let first = (self.windows).strips(strips.list.len(), strips.at, strips.smooth, test);
        let label = self.label;
        let (mut some, mut all) = (String::new(), String::new());
        let (mut each, mut turns) = (format!("_i{label}"), format!("(r{lo}..r{hi})"));
        for (k, (of, size)) in (first..).zip(&strips.list) {
            some += &format!("Some(u{k}), ");
            all += &format!("strips::<_, {size}>(h{of}, r{lo}, r{hi}), ");
            each = format!("({each}, s{k})");
            turns += &format!(".zip(u{k})");
        }
        self.line(depth, &format!("if let ({some}) = ({all}) {{"));
        self.labels.push(label);
        self.label += 1;
        self.line(depth + 1, &format!("'l{label}: for {each} in {turns} {{"));
        self.line(depth + 2, &format!("r{var} = _i{label};"));
        self.ops(f, ops, depth + 2)?;
        self.labels.pop();
        self.line(depth + 1, "}");
        self.line(depth, "} else {");
        self.windows = before.clone();
        self.windows.plain = true;
        self.turns(f, op, depth + 1, 0)?;
        self.windows = before;
        self.line(depth, "}");
        Ok(())
    }
}
