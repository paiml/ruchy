//! Bounds of a number that an `if` chose.
//!
//! What an `if` gives is stated as `c` and the one value, or not `c` and
//! the other. A bound that needs both cases then doubles the work of
//! `omega` with each `if` on the way to it. For numbers that are 0 or more
//! the bounds are stated as well, so that no case has to be taken. Nothing
//! is stated of a register that only one side of the `if` names.
//!
//! The rules are theorems of `lean/prelude_proofs.lean`, from
//! `chosen_sum_grows` to `chosen_at_most`.

use super::*;
use crate::rust::alias;

/// A sum of terms that are each 0 or more on both sides of a branch: by the
/// text of the term, the term and how often it is in the sum. The number 1
/// has no text.
type Top = BTreeMap<String, (Term, i128)>;

/// The number that is known, if it is one.
pub(super) fn whole(val: &Val) -> Option<Term> {
    match val {
        Val::Whole(t) => Some(t.clone()),
        _ => None,
    }
}

/// `a` with what `b` has, each term as often as `both` says.
fn joined(mut a: Top, b: Top, both: fn(i128, i128) -> Option<i128>) -> Option<Top> {
    for (text, (term, n)) in b {
        let (_, times) = a.entry(text).or_insert((term, 0));
        *times = both(*times, n)?;
    }
    Some(a)
}

/// `a` as often as `n` says.
fn times(mut a: Top, n: i128) -> Option<Top> {
    for (_, times) in a.values_mut() {
        *times = times.checked_mul(n).filter(|_| n >= 0)?;
    }
    Some(a)
}

fn written(top: &Top) -> Term {
    let mut sum = lit(0);
    for (term, n) in top.values().filter(|(_, n)| *n > 0) {
        let one = match (term.lit, n) {
            (Some(_), n) => lit(*n),
            (None, 1) => term.clone(),
            (None, n) => two(term, "*", &lit(*n)),
        };
        sum = match sum.lit {
            Some(0) => one,
            _ => two(&sum, "+", &one),
        };
    }
    sum
}

fn two(a: &Term, word: &str, b: &Term) -> Term {
    Term {
        text: format!("({} {word} {})", a.text, b.text),
        lit: None,
        vars: join(&a.vars, &b.vars),
    }
}

impl Walk<'_> {
    /// For each register whether one side of a branch is all that names it.
    /// Nothing looks at it after the branch.
    pub(super) fn own(&self, then: &[Op], other: &[Op]) -> Vec<bool> {
        let all = self.named.get_or_init(|| alias::named(self.func));
        let mut own = vec![false; all.len()];
        for side in [then, other] {
            let mut here = vec![0; all.len()];
            alias::count(side, &mut here);
            for (own, (here, all)) in own.iter_mut().zip(here.iter().zip(all)) {
                *own |= *here > 0 && here == all;
            }
        }
        own
    }

    /// The terms that are 0 or more wherever a branch from here goes:
    /// each is the number in a register that holds no less.
    pub(super) fn held(&self) -> BTreeSet<String> {
        let terms = self.state.iter().zip(&self.func.regs);
        terms
            .filter_map(|(val, ty)| match (val, range(ty)) {
                (Val::Whole(t), Some((0, _))) => Some(t.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// Whether `t` is 0 or more on both sides, by the terms that are.
    fn low(&self, held: &BTreeSet<String>, t: &Term) -> bool {
        let made = || match self.made.get(&t.text) {
            Some((BinOp::Add | BinOp::Mul, both)) => both.iter().all(|t| self.low(held, t)),
            _ => false,
        };
        t.lit
            .map_or_else(|| held.contains(&t.text) || made(), |n| n >= 0)
    }

    /// A sum that is no less than `t` on both sides. It goes only by which
    /// terms are 0 or more there. What the program checked on the way to `t`
    /// holds on one side alone, and is not used.
    fn top(&self, held: &BTreeSet<String>, t: &Term) -> Option<Top> {
        if let Some(n) = t.lit {
            return (n >= 0).then(|| Top::from([(String::new(), (lit(1), n))]));
        }
        if held.contains(&t.text) {
            return Some(Top::from([(t.text.clone(), (t.clone(), 1))]));
        }
        let (op, [x, y]) = self.made.get(&t.text)?;
        match (op, x.lit, y.lit) {
            (BinOp::Sub, ..) if self.low(held, y) => self.top(held, x),
            (BinOp::Add, ..) => joined(self.top(held, x)?, self.top(held, y)?, i128::checked_add),
            (BinOp::Mul, _, Some(n)) => times(self.top(held, x)?, n),
            (BinOp::Mul, Some(n), _) => times(self.top(held, y)?, n),
            _ => None,
        }
    }

    /// The bounds of `v`, the number in `reg`, which is `x` or `y`. `held`
    /// is from before the branch.
    pub(super) fn bounds(
        &self,
        held: &BTreeSet<String>,
        reg: Reg,
        [x, y, v]: [&Term; 3],
    ) -> Option<Prop> {
        let (0, most) = range(self.ty(reg))? else {
            return None;
        };
        let more = |a: i128, b: i128| Some(a.max(b));
        let top = self.top(held, x).zip(self.top(held, y));
        let top = top.and_then(|(x, y)| joined(x, y, more));
        let top = top.map_or_else(|| lit(most), |top| written(&top));
        Some(both(&rel(&lit(0), "<=", v), r"/\", &rel(v, "<=", &top)))
    }
}
