//! The whole numbers of a function as sums of products of its registers.
//!
//! `h * 64 + 64` is `64 h + 64`, so a loop from `h * 64` to there has 64
//! turns, whatever `h` is. A register that is written at two places stands
//! for itself, and may have changed between two uses, so what `apart` gives
//! only decides how a loop is written, never whether a check is left out.
//!
//! `after` is about values. Of the rows `(h * 8) * d`, `(h * 8 + 1) * d` and
//! so on each is the one before and `d`. Where it is proven that a product
//! fits, that sum is the same number: `product_apart` in
//! `lean/prelude_proofs.lean`. Written so, LLVM sees that the rows are at
//! fixed distances and reaches all of them from one register.

use super::inner;
use crate::ast::BinOp;
use crate::ir::{Const, Func, Op, Reg};
use crate::ordered::Map;
use std::collections::{HashMap, HashSet};

/// How often each product is in a number. The empty product is 1.
type Sum = Map<Vec<Reg>, i128>;

/// The most products of a sum, and the most factors of one: a longer number
/// stands for itself.
const MOST: usize = 8;

#[derive(Default)]
pub(super) struct Sums {
    of: HashMap<Reg, Sum>,
    /// The registers with one value in a call, or in a turn of the loop
    /// that writes them, as far as they are written.
    steady: HashSet<Reg>,
    /// The products that are the one in a register and another register.
    after: HashMap<*const Op, [Reg; 2]>,
    /// The numbers of the program, by the register that holds nothing else.
    literal: HashMap<Reg, i128>,
}

/// One product, this many times.
fn one(product: Vec<Reg>, times: i128) -> Sum {
    Map::from_iter([(product, times)])
}

/// `a + sign * b`.
fn plus(a: &Sum, b: &Sum, sign: i128) -> Option<Sum> {
    let mut sum = a.clone();
    for (product, n) in b.iter() {
        let all = sum.or_insert(product.clone(), 0);
        *all = all.checked_add(n.checked_mul(sign)?)?;
    }
    sum.retain(|_, n| *n != 0);
    Some(sum)
}

fn times(a: &Sum, b: &Sum) -> Option<Sum> {
    let mut all = Sum::new();
    for (p, n) in a.iter() {
        for (q, m) in b.iter() {
            let mut product = [p.as_slice(), q].concat();
            product.sort();
            all = plus(&all, &one(product, n.checked_mul(*m)?), 1)?;
        }
    }
    Some(all)
}

impl Sums {
    /// Of the function `f`.
    pub(super) fn of(f: &Func) -> Sums {
        let mut wrote: HashMap<Reg, u32> = f.params.iter().map(|p| (*p, 1)).collect();
        let mut sums = Sums::default();
        super::recursion::runs(f).for_each(|ops| super::window::writes(ops, &mut wrote));
        let whole = f.params.iter().filter(|p| wrote.get(p) == Some(&1));
        sums.steady.extend(whole);
        super::recursion::runs(f).for_each(|ops| sums.walk(ops, &wrote));
        sums
    }

    fn walk(&mut self, ops: &[Op], wrote: &HashMap<Reg, u32>) {
        let mut products = Vec::new();
        for op in ops {
            let once = |d: &Reg| wrote.get(d) == Some(&1);
            if let Op::Const(d, Const::Nat(n)) = op {
                self.literal.extend(once(d).then_some((*d, (*n).into())));
            }
            let made = match op {
                Op::Const(d, Const::Nat(n)) => Some((*d, one(Vec::new(), (*n).into()))),
                Op::Move(d, a) => Some((*d, self.sum(*a))),
                Op::Bin(d, kind, a, b) => self.made(*kind, *a, *b).map(|sum| (*d, sum)),
                _ => None,
            };
            let short = |s: &Sum| s.len() <= MOST && s.keys().all(|p| p.len() <= MOST);
            if let Some((d, sum)) = made.filter(|(d, s)| once(d) && short(s)) {
                if matches!(op, Op::Bin(_, BinOp::Mul, ..)) {
                    if let Some(last) = self.last(&products, &sum) {
                        self.after.insert(op, last);
                    }
                    products.push(d);
                }
                self.of.insert(d, sum);
            }
            if let Op::For(var, ..) = op {
                self.steady.extend(Some(*var).filter(once));
            }
            inner(op).into_iter().for_each(|ops| self.walk(ops, wrote));
            self.steady.extend(crate::verify::parts(op).0.filter(once));
        }
    }

    /// The register of `products` with all of `sum` but one register, and
    /// that one.
    fn last(&self, products: &[Reg], sum: &Sum) -> Option<[Reg; 2]> {
        let steady = |s: &Sum| s.keys().flatten().all(|r| self.steady.contains(r));
        products.iter().rev().find_map(|p| {
            let one = plus(sum, &self.sum(*p), -1)?;
            let (product, n) = one.iter().next().filter(|_| one.len() == 1)?;
            let [more] = product.as_slice() else {
                return None;
            };
            (*n == 1 && steady(sum) && steady(&one)).then_some([*p, *more])
        })
    }

    /// The register that has all of the product `op` but one register, and
    /// that one.
    pub(super) fn after(&self, op: &Op) -> Option<[Reg; 2]> {
        self.after.get(&std::ptr::from_ref(op)).copied()
    }

    fn made(&self, kind: BinOp, a: Reg, b: Reg) -> Option<Sum> {
        let (a, b) = (self.sum(a), self.sum(b));
        match kind {
            BinOp::Add => plus(&a, &b, 1),
            BinOp::Sub => plus(&a, &b, -1),
            BinOp::Mul => times(&a, &b),
            _ => None,
        }
    }

    fn sum(&self, r: Reg) -> Sum {
        let itself = || one(vec![r], 1);
        self.of.get(&r).cloned().unwrap_or_else(itself)
    }

    /// The number in `r`, if the program writes it out and `r` never holds
    /// anything else. A sum does not say so: `m - x` is 0 as one where `x` is
    /// what `m` was before.
    pub(super) fn number(&self, r: Reg) -> Option<i128> {
        self.literal.get(&r).copied()
    }

    /// The number in `a` less the one in `b`, if that is always the same.
    pub(super) fn apart(&self, a: Reg, b: Reg) -> Option<i128> {
        let left = plus(&self.sum(a), &self.sum(b), -1)?;
        match left.len() {
            0 => Some(0),
            1 => left.get(&Vec::new()).copied(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lowered(src: &str) -> crate::ir::Module {
        let typed = crate::check::check(&crate::parse::parse(src).unwrap()).unwrap();
        crate::lower::lower(&typed)
    }

    /// Does the whole numbers of `ops` from the values in `at`, and compares
    /// each product that `sums` has as an earlier one and a register. The
    /// products seen, and those of them.
    fn run(ops: &[Op], sums: &Sums, at: &mut HashMap<Reg, u64>, seen: &mut [Vec<*const Op>; 2]) {
        for op in ops {
            match op {
                Op::Const(d, Const::Nat(n)) => {
                    at.insert(*d, *n);
                }
                Op::Move(d, a) => {
                    let n = at[a];
                    at.insert(*d, n);
                }
                Op::Bin(d, kind, a, b) => {
                    let n = match kind {
                        BinOp::Add => at[a] + at[b],
                        BinOp::Sub => at[a] - at[b],
                        BinOp::Mul => at[a] * at[b],
                        _ => panic!("{op:?}"),
                    };
                    let tied = sums.after(op);
                    if let Some([row, more]) = tied {
                        assert_eq!(at[&row] + at[&more], n, "{op:?}");
                    }
                    if *kind == BinOp::Mul {
                        seen[0].push(op);
                        seen[1].extend(tied.map(|_| std::ptr::from_ref(op)));
                    }
                    at.insert(*d, n);
                }
                Op::For(var, lo, hi, ops) => {
                    for n in at[lo]..at[hi] {
                        at.insert(*var, n);
                        run(ops, sums, at, seen);
                    }
                }
                _ => {}
            }
        }
    }

    /// How many products `body` does, and how many are an earlier one and a
    /// register, for `h` 5 and `d` 7.
    fn tied(body: &str) -> [usize; 2] {
        let module = lowered(&format!(
            "def f (h : Nat) (d : Nat) : Nat :=\n{body}\ndef main : Nat := f 5 7\n"
        ));
        let f = module.fns.iter().find(|f| f.name == "f").unwrap();
        let mut at: HashMap<Reg, u64> = f.params.iter().copied().zip([5, 7]).collect();
        let mut seen = [Vec::new(), Vec::new()];
        run(&f.body, &Sums::of(f), &mut at, &mut seen);
        seen.map(|ops| ops.len())
    }

    #[test]
    fn a_row_is_the_one_before_and_its_length() {
        let rows = "  let a := (h * 8) * d\n  let b := (h * 8 + 1) * d\n  \
                    let c := d * (2 + h * 8)\n  a + b + c";
        assert_eq!(tied(rows), [6, 2]);
        assert_eq!(tied("  d * d + (d + 1) * d"), [2, 1]);
        assert_eq!(tied("  let a := (h + 3) * d\n  a + (h + 4) * d"), [2, 1]);
        // Two rows on, one less, and one more of a number: none is it.
        assert_eq!(tied("  h * d + (h + 2) * d"), [2, 0]);
        assert_eq!(tied("  (h + 1) * d + h * d"), [2, 0]);
        assert_eq!(tied("  h * 8 + (h + 1) * 8"), [2, 0]);
        let turns = "  let mut t := 0\n  for i in 0..3 do\n    \
                     t := t + i * d + (i + 1) * d\n  t";
        assert_eq!(tied(turns), [6, 3]);
    }

    #[test]
    fn a_register_written_again_is_not_what_it_was() {
        let moved = "  let mut m := h\n  let a := m * d\n  m := m + 3\n  a + (m + 1) * d";
        assert_eq!(tied(moved), [2, 0]);
        let moved = "  let mut e := d\n  let a := h * e\n  e := 9\n  a + (h + 1) * e";
        assert_eq!(tied(moved), [2, 0]);
        // The first product is of another list of operations.
        let inside = "  let mut t := h * d\n  for i in 0..h do\n    t := t + (h + 1) * d\n  t";
        assert_eq!(tied(inside), [6, 0]);
    }

    #[test]
    fn a_number_too_long_or_too_large_stands_for_itself() {
        let long: Vec<String> = (0..10)
            .map(|k| format!("  let a{k} := h + {k}\n"))
            .collect();
        let product: Vec<String> = (0..10).map(|k| format!("a{k}")).collect();
        let long = format!("{}  {}", long.concat(), product[..9].join(" * "));
        assert_eq!(tied(&long)[1], 0);
        let most = one(vec![0], i128::MAX);
        assert_eq!(plus(&most, &most, 1), None);
        assert_eq!(times(&most, &one(Vec::new(), 2)), None);
    }

    /// The turns of the loops of `body` that are always as many.
    fn turns(body: &str) -> Vec<Option<i128>> {
        let module = lowered(&format!(
            "def f (h : Nat) (d : Nat) : Nat :=\n  let mut t := 0\n{body}  t\n\
             def main : Nat := f 5 7\n"
        ));
        let f = module.fns.iter().find(|f| f.name == "f").unwrap();
        let sums = Sums::of(f);
        let loops = f.body.iter().filter_map(|op| match op {
            Op::For(_, lo, hi, _) => Some(sums.apart(*hi, *lo)),
            _ => None,
        });
        loops.collect()
    }

    #[test]
    fn a_loop_has_so_many_turns_whatever_the_registers_hold() {
        let body: String = [
            "h * 64..h * 64 + 64",
            "d - 1..d + 62",
            "1..64",
            "0..d",
            "h..d + h",
        ]
        .map(|range| format!("  for i in {range} do\n    t := t + i\n"))
        .concat();
        let want = [Some(64), Some(63), Some(63), None, None];
        assert_eq!(turns(&body), want);
        assert_eq!(turns("  for i in h..h do\n    t := t + i\n"), [Some(0)]);
    }
}
