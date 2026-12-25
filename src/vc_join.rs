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
use crate::ordered::{Map, Set};
use crate::rust::alias;

/// A sum of terms that are each 0 or more on both sides of a branch: how
/// often each is in it. The number 1 has no text.
type Top<'a> = Map<&'a str, i128>;

/// The two parts of `(a + b)` and the word between them. A number is
/// `(3 : Int)`. Each part is shorter than `text`.
fn parts(text: &str) -> Option<(&str, &str, &str)> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0;
    for (at, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ' ' if depth == 0 => {
                let (word, b) = inner[at + 1..].split_once(' ')?;
                return Some((&inner[..at], word, b));
            }
            _ => {}
        }
    }
    None
}

fn number(text: &str) -> Option<i128> {
    parts(text)
        .filter(|(_, word, _)| *word == ":")?
        .0
        .parse()
        .ok()
}

/// Whether `text` is 0 or more on both sides, by the terms `held` that are.
fn low(held: &Set<String>, text: &str) -> bool {
    let sum = || match parts(text) {
        Some((n, ":", _)) => n.parse().is_ok_and(|n: i128| n >= 0),
        Some((a, "+" | "*", b)) => low(held, a) && low(held, b),
        _ => false,
    };
    held.contains(text) || sum()
}

/// A sum that is no less than `text` on both sides. It goes only by which
/// terms are 0 or more there. What the program checked on the way to `text`
/// holds on one side alone, and is not used.
fn top<'a>(held: &Set<String>, text: &'a str) -> Option<Top<'a>> {
    if let Some(n) = number(text) {
        return (n >= 0).then(|| Map::from_iter([("", n)]));
    }
    if held.contains(text) {
        return Some(Map::from_iter([(text, 1)]));
    }
    match parts(text)? {
        (a, "-", b) if low(held, b) => top(held, a),
        (a, "+", b) => joined(top(held, a)?, top(held, b)?, i128::checked_add),
        (a, "*", b) => match (number(a), number(b)) {
            (_, Some(n)) => times(top(held, a)?, n),
            (Some(n), _) => times(top(held, b)?, n),
            _ => None,
        },
        _ => None,
    }
}

/// The number that is known, if it is one.
pub(super) fn whole(val: &Val) -> Option<Term> {
    match val {
        Val::Whole(t) => Some(t.clone()),
        _ => None,
    }
}

/// What one side of a branch gives, whose facts are `facts`. A term too long
/// to repeat has a name there, and nothing after the branch would say of what:
/// so this is the term again.
pub(super) fn spelled(val: Val, facts: &[Prop]) -> Val {
    let named = whole(&val).map(|t| format!("({} = ", t.text));
    let term = named.and_then(|named| {
        let is = |f: &Prop| Some(read(f.text.strip_prefix(&named)?.strip_suffix(')')?));
        facts.iter().find_map(is)
    });
    term.filter(|t| t.text.len() > LONG).map_or(val, Val::Whole)
}

/// `a` with what `b` has, each term as often as `both` says.
fn joined<'a>(mut a: Top<'a>, b: Top<'a>, both: fn(i128, i128) -> Option<i128>) -> Option<Top<'a>> {
    for (text, n) in b {
        let times = a.or_insert(text, 0);
        *times = both(*times, n)?;
    }
    Some(a)
}

/// `a` as often as `n` says.
fn times(mut a: Top, n: i128) -> Option<Top> {
    for times in a.values_mut() {
        *times = times.checked_mul(n).filter(|_| n >= 0)?;
    }
    Some(a)
}

/// The term `text`, with the unknowns it names.
fn read(text: &str) -> Term {
    let words = text.split(|c: char| !c.is_ascii_alphanumeric());
    let vars = words.filter_map(|w| w.strip_prefix('v')?.parse().ok());
    Term {
        text: text.to_string(),
        lit: None,
        vars: vars.collect(),
    }
}

fn written(top: &Top) -> Term {
    let mut sum = lit(0);
    for (text, n) in top.iter().filter(|(_, n)| **n > 0) {
        let one = match (*text, n) {
            ("", n) => lit(*n),
            (text, 1) => read(text),
            (text, n) => two(&read(text), "*", &lit(*n)),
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
    pub(super) fn held(&self) -> Set<String> {
        let terms = self.state.iter().zip(&self.func.regs);
        terms
            .filter_map(|(val, ty)| match (val, range(ty)) {
                (Val::Whole(t), Some((0, _))) => Some(t.text.clone()),
                _ => None,
            })
            .collect()
    }

    /// The bounds of `v`, the number in `reg`, which is `x` or `y`. `held`
    /// is from before the branch.
    pub(super) fn bounds(
        &self,
        held: &Set<String>,
        reg: Reg,
        [x, y, v]: [&Term; 3],
    ) -> Option<Prop> {
        let (0, most) = range(self.ty(reg))? else {
            return None;
        };
        let more = |a: i128, b: i128| Some(a.max(b));
        let top = top(held, &x.text).zip(top(held, &y.text));
        let top = top.and_then(|(x, y)| joined(x, y, more));
        let top = top.map_or_else(|| lit(most), |top| written(&top));
        Some(both(&rel(&lit(0), "<=", v), r"/\", &rel(v, "<=", &top)))
    }
}
