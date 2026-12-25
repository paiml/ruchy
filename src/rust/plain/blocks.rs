//! Sums of small whole numbers, added up by blocks in a small type.
//!
//! `for i in 0..a.len do s := s + a[i] * b[i]` asks at every turn whether the
//! sum, a `u64`, still fits, and that keeps the compiler from using vector
//! instructions. If the elements are bytes, no term is above 65,025, so the
//! sum of 66,051 of them fits a `u32`. So the loop goes over blocks of so
//! many elements, adds each up in a `u32`, and asks once for each block
//! whether the sum of all still fits. No term is below zero, so the sums only
//! grow: one of the blocks' sums is too large exactly when one of the loop's
//! was. A count, whose terms are at most 1, goes by blocks of 255 in a `u8`.
//!
//! The reason is `block_sum_fits` and `block_sum_grows` in
//! `lean/prelude_proofs.lean`. A loop that does not have this shape is
//! written as it is.

use super::{Expr, Reg, Ty, Writer, R};
use crate::ast::BinOp;
use crate::ir::Op;
use std::collections::{BTreeMap, BTreeSet};

/// The fewest elements of a block for which it is worth its own sum.
const LEAST: u128 = 128;

/// The sum that a loop adds to, and the name of the sum of a block.
pub(super) struct Sum {
    pub sum: Reg,
    name: String,
    ty: &'static str,
}

/// A loop of the shape.
pub(super) struct Block {
    sum: Reg,
    /// The type of the sum of a block, and the elements of a block.
    ty: &'static str,
    long: u128,
    /// The slices of which every turn reads its element.
    slices: Vec<Reg>,
}

/// What a loop's body adds, as far as it has been read.
struct Terms<'w, 'a> {
    w: &'w Writer<'a>,
    var: Reg,
    /// The sum, and what is written to it next.
    sum: Option<Reg>,
    next: BTreeSet<Reg>,
    /// The most that a register can be.
    most: BTreeMap<Reg, u128>,
    /// The most that all turns' additions come to, for each turn.
    added: u128,
    slices: Vec<Reg>,
}

impl Terms<'_, '_> {
    /// The most that `reg` can be, if that is known.
    fn most(&self, reg: Reg) -> Option<u128> {
        let known = self.most.get(&reg).copied();
        known.or_else(|| self.w.numbers.get(&reg).map(|n| u128::from(*n)))
    }

    /// Reads the operations; `always` if every turn does them.
    fn list(&mut self, ops: &[Op], always: bool) -> Option<()> {
        ops.iter().try_for_each(|op| self.op(op, always))
    }

    fn op(&mut self, op: &Op, always: bool) -> Option<()> {
        let nat = |reg: Reg| *self.w.ty(reg) == Ty::Nat;
        match op {
            Op::Const(..) => Some(()),
            Op::Tuple(_, parts) if parts.is_empty() => Some(()),
            // The place is right at every turn, or the first that is not
            // ends the loop: so it may be asked before.
            Op::Index(d, a, i) if *i == self.var && !self.w.arrays.contains_key(a) => {
                let name = &self.w.names.get(a)?.text;
                if !self.slices.contains(a) {
                    always.then(|| self.slices.push(*a))?;
                }
                let most = match self.w.prims.style().small.get(name) {
                    Some(&"u8") => u128::from(u8::MAX),
                    Some(&"u16") => u128::from(u16::MAX),
                    Some(&"u32") => u128::from(u32::MAX),
                    _ => return self.free(*d),
                };
                self.most.insert(*d, most);
                self.free(*d)
            }
            Op::Bin(d, BinOp::Add, a, b) if self.is_sum(*a) != self.is_sum(*b) => {
                let (sum, term) = if self.is_sum(*a) { (*a, *b) } else { (*b, *a) };
                self.added = self.added.checked_add(self.most(term)?)?;
                self.sum = Some(sum);
                (self.next.insert(*d) && self.w.reads[*d as usize] == 1).then_some(())
            }
            Op::Move(d, from) => (self.sum == Some(*d) && self.next.remove(from)).then_some(()),
            Op::Bin(d, op @ (BinOp::Add | BinOp::Mul), a, b) if nat(*a) => {
                let (a, b) = (self.most(*a)?, self.most(*b)?);
                let most = match op {
                    BinOp::Add => a.checked_add(b),
                    _ => a.checked_mul(b),
                };
                // So none of them can fail.
                let most = most.filter(|most| *most <= u128::from(u32::MAX))?;
                self.most.insert(*d, most);
                self.free(*d)
            }
            Op::Bin(
                d,
                BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge,
                a,
                b,
            ) if ![a, b].iter().any(|r| self.is_sum(**r) || **r == self.var) => self.free(*d),
            Op::If(_, then, other) => {
                self.list(then, false)?;
                self.list(other, false)
            }
            _ => None,
        }
    }

    /// Whether `reg` is a number from before the loop that changes.
    fn is_sum(&self, reg: Reg) -> bool {
        let outside = self.w.writes[reg as usize] > 1 && self.w.names.contains_key(&reg);
        outside && *self.w.ty(reg) == Ty::Nat && self.sum.is_none_or(|sum| sum == reg)
    }

    /// Whether `d` is written here only.
    fn free(&self, d: Reg) -> Option<()> {
        (self.w.writes[d as usize] == 1).then_some(())
    }
}

impl<'a> Writer<'a> {
    /// The loop `for var in lo..` with its body, if it has the shape.
    pub(super) fn block(&self, var: Reg, lo: Reg, ops: &[Op]) -> Option<Block> {
        let mut terms = Terms {
            w: self,
            var,
            sum: None,
            next: BTreeSet::new(),
            most: BTreeMap::new(),
            added: 0,
            slices: Vec::new(),
        };
        terms.list(ops, true)?;
        let sum = terms.sum.filter(|_| terms.next.is_empty())?;
        // Nothing but its own steps reads the sum.
        let (mut steps, mut read) = (0, 0);
        tally(ops, sum, &mut steps, &mut read);
        let (ty, all) = match terms.added {
            1 => ("u8", u128::from(u8::MAX)),
            _ => ("u32", u128::from(u32::MAX)),
        };
        let long = all.checked_div(terms.added)?;
        // A slice has one name here, also where the program has two.
        let mut seen = BTreeSet::new();
        let mut slices = terms.slices;
        slices.retain(|a| seen.insert(self.names[a].text.clone()));
        let fits = self.numbers.get(&lo) == Some(&0)
            && read == steps as usize
            && long >= LEAST
            && !slices.is_empty();
        fits.then_some(Block {
            sum,
            ty,
            long,
            slices,
        })
    }

    /// Writes the loop over blocks of the slices, for the first `end`
    /// elements of each.
    pub(super) fn blocks(&mut self, b: &Block, var: Reg, end: &str, ops: &'a [Op]) -> R<()> {
        self.settle(ops);
        let (sum, long) = (self.names[&b.sum].text.clone(), b.long);
        let (mut some, mut one) = (Vec::new(), Vec::new());
        let mut parts = BTreeMap::new();
        for a in &b.slices {
            let (part, item) = (self.fresh(), self.fresh());
            let slice = self.names[a].text.clone();
            let whole = match end == format!("{slice}.len()") {
                true => slice.clone(),
                false => format!("{slice}[..{end}]"),
            };
            some.push((part.clone(), format!("{whole}.chunks({long})")));
            one.push((format!("&{item}"), format!("{part}.iter()")));
            parts.insert(slice, item);
        }
        let name = self.fresh();
        self.names.insert(var, Expr::name("()"));
        self.window = Some(super::lanes::Window::of_one(var, parts));
        self.block = Some(Sum {
            sum: b.sum,
            name: name.clone(),
            ty: b.ty,
        });
        let inner = self.apart(|w| w.around(ops, true, &over(&one), |_| Ok(())));
        self.window = None;
        self.block = None;
        self.line(&format!(
            "{}{{\nlet mut {name}: {} = 0;\n{}{sum} = {sum}.checked_add(u64::from({name})).expect(\"integer overflow\");\n}}",
            over(&some),
            b.ty,
            inner?
        ));
        Ok(())
    }

    /// The step of the sum of a block, if there is one: `n += e`.
    pub(super) fn block_step(&mut self, a: Reg, b: Reg) -> bool {
        let Some(block) = &self.block else {
            return false;
        };
        let term = match (block.sum == a, block.sum == b) {
            (true, false) => b,
            (false, true) => a,
            _ => return false,
        };
        let (name, ty) = (block.name.clone(), block.ty);
        let e = self.take(term);
        let e = if e.literal() { e } else { e.cast(ty) };
        self.line(&format!("{name} += {};", e.text));
        true
    }
}

/// `for (x, y) in a.zip(b) `.
fn over(all: &[(String, String)]) -> String {
    let mut all = all.iter();
    let (mut names, mut over) = all.next().cloned().unwrap_or_default();
    for (name, from) in all {
        names = format!("({names}, {name})");
        over += &format!(".zip({from})");
    }
    format!("for {names} in {over} ")
}

/// How many operations write `sum`, and how many read it.
fn tally(ops: &[Op], sum: Reg, writes: &mut u32, reads: &mut usize) {
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        *writes += u32::from(dst == Some(sum));
        *reads += read.iter().filter(|r| **r == sum).count();
        for ops in crate::rust::inner(op) {
            tally(ops, sum, writes, reads);
        }
    }
}
