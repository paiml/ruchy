//! Runs a nest that adds the rows of a table into a small one, eight rows
//! at a time.
//!
//! In `for r .. do for i in 0..16 do .. for j in 0..i + 1 do a[i * 16 + j]
//! := a[i * 16 + j] + ..` the loop over `j` is short, so what LLVM makes of
//! it depends on whether it unrolls it whole and which of the parts it then
//! pairs up. With eight turns of the loop over `r` done together inside the
//! one over `j`, each element of `a` is loaded once for eight sums. So such
//! a nest is written twice: over blocks of eight turns, and as it was, for
//! the turns that are left.
//!
//! Every element gets the same terms in the same order, so the bits are the
//! same. That holds as:
//!
//! - Each vector the nest writes is used in one of its loops only, at one
//!   place, which does not depend on `r`. Two turns of the loops over `i`
//!   and `j` never have the same place: `fold_places_differ` in
//!   `lean/prelude_proofs.lean`. So all the nest does to an element is in
//!   one turn of these, and there the eight turns of `r` stand in order.
//! - No other value goes from one turn of `r` to the next: each register the
//!   nest writes is written at one place, before it is read, and nothing
//!   outside the nest names it.
//! - Nothing in the nest can fault, print or leave it. The arithmetic on
//!   whole numbers and the places are proven, so this waits for
//!   `RUCHY_LEAN`; the rest is on a list of operations that cannot fail.
//!
//! The operations are written as anywhere else, each after the name of its
//! theorem, and each runs with values it had in the nest as it was. One that
//! is the same for all eight turns is done once.

use super::{alias, bare, copied, inner, reg_ty, Emit, R};
use crate::ast::{BinOp, UnOp};
use crate::ir::{Const, Func, Op, Reg};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// How many turns of the outer loop are done together.
const ROWS: u64 = 8;

/// The most turns of each inner loop: for longer ones the table does not
/// stay in the cache nearest to the core.
const MOST: i64 = 64;

/// The fewest turns of the innermost loop, at the last turn of the one
/// around it. LLVM unrolls a shorter one whole, which is faster than the
/// blocks, on arm64 and x86-64: `bench/r4/HISTORY.md`.
const LEAST: i64 = 16;

/// The variable of a loop, its first value and its end.
type Range = [Reg; 3];

/// A loop: its range, what it does before the loop in it, and that loop.
struct Level<'m> {
    range: Range,
    ops: Vec<&'m Op>,
    next: Option<&'m Op>,
}

/// A nest of three loops that can be written in blocks.
pub(super) struct Nest<'m> {
    levels: [Level<'m>; 3],
    /// The registers whose values differ among the turns of a block.
    vary: HashSet<Reg>,
}

/// A whole number as `c + ci * i + cj * j`.
type Sum = [i64; 3];

/// The unit value at the end of a loop, which nothing reads.
fn idle(op: &Op, named: &[u32]) -> bool {
    matches!(op, Op::Tuple(d, items) if items.is_empty() && named.get(*d as usize) == Some(&1))
}

/// The loop `op`, unless it has two loops in it or does something after
/// the one it has.
fn level<'m>(op: &'m Op, named: &[u32]) -> Option<Level<'m>> {
    let Op::For(var, lo, hi, body) = op else {
        return None;
    };
    let mut ops: Vec<&Op> = body.iter().filter(|op| !idle(op, named)).collect();
    let next = ops.pop_if(|op| matches!(op, Op::For(..)));
    ops.iter().all(|op| inner(op).is_empty()).then_some(Level {
        range: [*var, *lo, *hi],
        ops,
        next,
    })
}

/// Whether `kind` can fault on whole numbers.
fn counts(kind: BinOp) -> bool {
    matches!(
        kind,
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
    )
}

/// The three loops of the nest `op`, from the outer one in.
fn levels<'m>(op: &'m Op, named: &[u32]) -> Option<[Level<'m>; 3]> {
    let rows = level(op, named)?;
    let middle = level(rows.next?, named)?;
    let deep = level(middle.next?, named)?;
    deep.next.is_none().then_some([rows, middle, deep])
}

/// Whether two turns of the inner loops never have the same of these places:
/// see `fold_places_differ`. The innermost loop has `turns` turns at most.
fn apart((depth, [_, ci, cj]): &(usize, Sum), turns: i64) -> bool {
    match depth {
        1 => *ci >= 1 && *cj == 0,
        2 => *cj >= 1 && cj.checked_mul(turns - 1).is_some_and(|w| w < *ci),
        _ => false,
    }
}

fn plus(a: Sum, b: Sum) -> Option<Sum> {
    let [x, y, z] = [0, 1, 2].map(|k| a[k].checked_add(b[k]));
    Some([x?, y?, z?])
}

/// The product, if one of the two is a constant.
fn times(a: Sum, b: Sum) -> Option<Sum> {
    let (of, by) = match (a, b) {
        (of, [by, 0, 0]) | ([by, 0, 0], of) => (of, by),
        _ => return None,
    };
    let [x, y, z] = of.map(|c| c.checked_mul(by));
    Some([x?, y?, z?])
}

/// What is known of the registers of a nest.
#[derive(Default)]
struct Known {
    /// Those written so far.
    made: HashSet<Reg>,
    sums: HashMap<Reg, Sum>,
    vary: HashSet<Reg>,
    /// The vectors the nest writes.
    wrote: HashSet<Reg>,
    /// The loop each of these is used in, and the place.
    places: HashMap<Reg, (usize, Sum)>,
}

impl Known {
    /// What is known at the end of a nest, and how many turns its innermost
    /// loop has at most. `None` if two turns of the outer loop could not
    /// change places.
    fn of(levels: &[Level; 3]) -> Option<(Known, i64)> {
        let [row, lo, hi] = levels[0].range;
        let mut known = Known::default();
        known.vary.insert(row);
        known.made.insert(row);
        let mut dsts: HashSet<Reg> = levels.iter().map(|l| l.range[0]).collect();
        for op in levels.iter().flat_map(|l| l.ops.iter()) {
            dsts.extend(crate::verify::parts(op).0);
            if let Op::SetIndex(d, ..) = op {
                known.wrote.insert(*d);
            }
        }
        if dsts.contains(&lo) || dsts.contains(&hi) {
            return None;
        }
        let (mut last, mut turns) = (0, 0);
        for (depth, Level { range, ops, .. }) in levels.iter().enumerate() {
            if depth > 0 {
                let (from, end) = known.range(depth, *range, last)?;
                (last, turns) = (end - 1, end - from);
            }
            for op in ops {
                if known.early(&dsts, op) {
                    return None;
                }
                known.add(depth, op)?;
            }
        }
        Some((known, turns))
    }

    /// Whether `op` reads a register of the nest, `dsts`, before it is
    /// written.
    fn early(&self, dsts: &HashSet<Reg>, op: &Op) -> bool {
        (crate::verify::parts(op).1.iter())
            .any(|r| dsts.contains(r) && !self.made.contains(r) && !self.wrote.contains(r))
    }

    /// Adds what the operation of the loop `depth` gives. `None` if two
    /// turns of the outer loop could then not change places.
    fn add(&mut self, depth: usize, op: &Op) -> Option<()> {
        if let Op::Index(_, a, i) | Op::SetIndex(_, a, i, _) = op {
            if self.wrote.contains(a) {
                let here = (depth, *self.sums.get(i)?);
                if *self.places.entry(*a).or_insert(here) != here {
                    return None;
                }
            }
        }
        if matches!(op, Op::SetIndex(..)) {
            return Some(());
        }
        let (dst, read) = crate::verify::parts(op);
        let d = dst?;
        if read
            .iter()
            .any(|r| self.vary.contains(r) || self.wrote.contains(r))
        {
            self.vary.insert(d);
        }
        if let Some(sum) = self.sum(op) {
            self.sums.insert(d, sum);
        }
        self.made.insert(d).then_some(())
    }

    /// What `op` gives as a sum, if it is one.
    fn sum(&self, op: &Op) -> Option<Sum> {
        let sum = |r: &Reg| self.sums.get(r).copied();
        match op {
            Op::Const(_, Const::Nat(n)) => i64::try_from(*n).ok().map(|n| [n, 0, 0]),
            Op::Move(_, a) => sum(a),
            Op::Bin(_, BinOp::Add, a, b) => sum(a).zip(sum(b)).and_then(|(a, b)| plus(a, b)),
            Op::Bin(_, BinOp::Mul, a, b) => sum(a).zip(sum(b)).and_then(|(a, b)| times(a, b)),
            _ => None,
        }
    }

    /// The values from which and below which the variable of an inner loop
    /// runs, the second at the last turn of the loop around it, `last`.
    fn range(&mut self, depth: usize, [var, lo, hi]: Range, last: i64) -> Option<(i64, i64)> {
        let [from, 0, 0] = *self.sums.get(&lo)? else {
            return None;
        };
        let [c, ci, 0] = *self.sums.get(&hi)? else {
            return None;
        };
        let end = ci.checked_mul(last)?.checked_add(c)?;
        let mut sum = [0; 3];
        sum[depth] = 1;
        self.sums.insert(var, sum);
        (ci >= 0 && 0 <= from && from < end && end <= MOST && self.made.insert(var))
            .then_some((from, end))
    }
}

impl<'m> Emit<'m> {
    /// Whether `op` can do nothing but give its value. `names` holds how
    /// many places in the nest name each register.
    fn quiet(&self, f: &Func, op: &Op, names: &[u32]) -> bool {
        // One that a window around the nest serves is left to it.
        if self.windows.element(op).is_some() || self.windows.value(op).is_some() {
            return false;
        }
        let small = |r: &Reg| reg_ty(f, *r).is_ok_and(copied);
        let own = |r: &Reg| names.get(*r as usize) == self.named.get(*r as usize);
        let proven = self.proofs.contains_key(&std::ptr::from_ref(op));
        if let Op::SetIndex(d, a, _, v) = op {
            return d == a && proven && self.held.contains(a) && small(v);
        }
        let dst = crate::verify::parts(op).0;
        dst.is_some_and(|d| small(&d) && own(&d)) && self.safe(f, op, proven)
    }

    /// Whether `op`, which writes no vector, is of a kind that cannot fault.
    fn safe(&self, f: &Func, op: &Op, proven: bool) -> bool {
        let whole = |r: &Reg| matches!(reg_ty(f, *r).map(bare), Ok(Ty::Int | Ty::Nat));
        match op {
            Op::Index(_, a, _) => proven && self.held.contains(a),
            Op::Const(..) | Op::Move(..) => true,
            Op::Bin(_, kind, a, _) => {
                reg_ty(f, *a).is_ok_and(copied) && (proven || !whole(a) || !counts(*kind))
            }
            Op::Un(_, UnOp::Neg, a) => proven || !whole(a),
            _ => false,
        }
    }

    /// The nest `op`, if it can be written in blocks and is of the kind that
    /// is worth it: its innermost loop adds to elements of a vector.
    pub(super) fn nest(&self, f: &Func, op: &'m Op) -> Option<Nest<'m>> {
        let levels = levels(op, &self.named)?;
        let mut names = vec![0; self.named.len()];
        alias::count(std::slice::from_ref(op), &mut names);
        let own = |r: &Reg| names.get(*r as usize) == self.named.get(*r as usize);
        let nat = |r: &Reg| matches!(reg_ty(f, *r), Ok(Ty::Nat));
        let ranges = levels.each_ref().map(|l| l.range);
        let mut ops = levels.iter().flat_map(|l| l.ops.iter());
        if !ranges.iter().flatten().all(nat)
            || !ranges.iter().all(|[var, ..]| own(var))
            // The copy for the turns left starts at another value of `lo`.
            || names.get(ranges[0][1] as usize) != Some(&1)
            || !ops.all(|op| self.quiet(f, op, &names))
        {
            return None;
        }
        let (known, turns) = Known::of(&levels)?;
        let sums = |op: &&Op| matches!(op, Op::Index(_, a, _) if known.wrote.contains(a));
        let good = turns >= LEAST
            && known.places.values().all(|p| apart(p, turns))
            && levels[2].ops.iter().any(sums);
        good.then_some(Nest {
            levels,
            vary: known.vary,
        })
    }

    /// Writes the blocks of `nest`, and gives the name of the first turn
    /// that is left.
    pub(super) fn blocks(&mut self, f: &'m Func, nest: &Nest<'m>, depth: usize) -> R<String> {
        let [_, lo, hi] = nest.levels[0].range;
        let from = format!("n{}", self.label);
        self.label += 1;
        self.line(depth, &format!("let mut {from} = r{lo};"));
        self.line(
            depth,
            &format!("while r{hi}.saturating_sub({from}) >= {ROWS} {{"),
        );
        for (k, level) in nest.levels.iter().enumerate() {
            let inside = depth + 1 + k;
            if k > 0 {
                let [var, lo, hi] = level.range;
                self.line(inside - 1, &format!("for i in r{lo}..r{hi} {{"));
                self.line(inside, &format!("r{var} = i;"));
            }
            self.eight(f, nest, k, &from, inside)?;
        }
        self.line(depth + 2, "}");
        self.line(depth + 1, "}");
        self.line(depth + 1, &format!("{from} = {from}.wrapping_add({ROWS});"));
        self.line(depth, "}");
        Ok(from)
    }

    /// The operations of one loop of a block: those that are the same for
    /// all its turns, and the others for each turn.
    fn eight(&mut self, f: &'m Func, nest: &Nest<'m>, k: usize, from: &str, depth: usize) -> R<()> {
        let reads = |ops: &[&Op]| -> HashSet<Reg> {
            (ops.iter())
                .flat_map(|op| crate::verify::parts(op).1)
                .collect()
        };
        let varies = |op: &Op| match op {
            Op::SetIndex(..) => true,
            _ => (crate::verify::parts(op).0).is_some_and(|d| nest.vary.contains(&d)),
        };
        let makes = |level: &Level, r: Reg| {
            let mut dsts = level.ops.iter().map(|op| crate::verify::parts(op).0);
            nest.vary.contains(&r) && dsts.any(|d| d == Some(r))
        };
        let Level { ops, .. } = &nest.levels[k];
        // What the loops around made for each turn, and what those inside
        // read of what this one makes.
        let mut given: Vec<Reg> = (reads(ops).into_iter())
            .filter(|r| nest.levels[..k].iter().any(|l| makes(l, *r)))
            .collect();
        given.sort_unstable();
        let mut kept: Vec<Reg> = (nest.levels[k + 1..].iter())
            .flat_map(|l| reads(&l.ops))
            .filter(|r| makes(&nest.levels[k], *r))
            .collect();
        kept.sort_unstable();
        kept.dedup();
        for op in ops.iter().filter(|op| !varies(op)) {
            self.op(f, op, depth)?;
        }
        if !ops.iter().any(|op| varies(op)) {
            return Ok(());
        }
        for r in &kept {
            let zero = match bare(reg_ty(f, *r)?) {
                Ty::Bool => "false",
                Ty::F64 | Ty::F32 => "0.0",
                _ => "0",
            };
            let ty = self.ty(reg_ty(f, *r)?)?;
            self.line(
                depth,
                &format!("let mut t{r}: [{ty}; {ROWS}] = [{zero}; {ROWS}];"),
            );
        }
        let [var, ..] = nest.levels[0].range;
        self.line(depth, &format!("for k in 0..{ROWS}u64 {{"));
        self.line(depth + 1, &format!("r{var} = {from}.wrapping_add(k);"));
        for r in given {
            self.line(depth + 1, &format!("r{r} = t{r}[k as usize];"));
        }
        for op in ops.iter().filter(|op| varies(op)) {
            self.op(f, op, depth + 1)?;
        }
        for r in kept {
            self.line(depth + 1, &format!("t{r}[k as usize] = r{r};"));
        }
        self.line(depth, "}");
        Ok(())
    }
}
