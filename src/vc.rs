//! The obligations of a module as Lean 4 theorems.
//!
//! A walk of each function's IR keeps, for every register, what is
//! known of the value it holds: a whole number as a term over unknowns,
//! a `Bool` as a statement, a vector as the term of its length. At each
//! place where the interpreter would fault (`oblige.rs` lists them, in
//! the same order) the walk states what must hold there, under the facts
//! that hold on the way to it. Each statement is one theorem over Lean's
//! `Int`, to be proven by `omega`.
//!
//! What the walk takes as true, and why it is:
//! - A register of type `Int` or `Nat` holds a number of that type.
//! - A `requires` holds in the body: it is checked on entry.
//! - After a place that can fault, what it checks holds: the program
//!   went on.
//! - In a branch, its condition; after an `if`, a register written in a
//!   branch holds what that branch left in it.
//! - In a `for`, the counter is from the low bound up to below the high
//!   one, when the body writes neither the counter nor the high bound.
//! - A register written in a loop, or in a block that a `break` leaves,
//!   holds any value of its type, there and afterwards. One exception:
//!   a vector that is only written by replacing its own elements keeps
//!   its length.
//! - `zeros n` and `fill n v` have length `n`; a list has as many elements as are
//!   written; replacing an element keeps the length.
//! - The quotient and the remainder of a division by a literal above
//!   zero lie between zero and the dividend, or below the divisor.
//!
//! What is not stated, and so is never proven here: that a `total`
//! function ends (`total.rs` has its own rules), contracts, the
//! precondition of a built-in, negation on a `Nat`, and any place where
//! a value the statement needs is not tracked.
//!
//! A length the type of a register states is taken as true of the
//! vector in it: `Vec T 3` has three elements, and every `Vec T n` of
//! one function has the same number, whatever it is. The checker is
//! what makes this so. It gives a length to a type only where the
//! length is known, a call needs the lengths of its arguments to agree
//! with the names of the parameters, and a vector is opened under a new
//! name only in the outermost block of a function, so that one name is
//! one length for the whole of a call.

use crate::ast::{BinOp, UnOp};
use crate::ir::{Const, Func, Module, Op, Reg};
use crate::oblige::{Kind, Obligation, Status};
use crate::types::{Size, Ty, TypeDef, TypeDefBody};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The Lean release the statements are written for and checked with.
pub const LEAN_VERSION: &str = "4.15.0";

/// The axioms a proof may rest on: those of Lean's own logic that
/// `omega` uses. A proof that failed rests on `sorryAx`.
const AXIOMS: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

const INT_MIN: i128 = i64::MIN as i128;
const INT_MAX: i128 = i64::MAX as i128;
const NAT_MAX: i128 = u64::MAX as i128;

/// A term this long is given a name, so that no statement grows with
/// the length of the code before it.
const LONG: usize = 160;

/// A whole number: Lean text over the unknowns `vars`.
#[derive(Clone, Debug, PartialEq)]
struct Term {
    text: String,
    /// Its value, when it is a literal.
    lit: Option<i128>,
    vars: BTreeSet<u32>,
}

/// A statement: Lean text over the unknowns `vars`.
#[derive(Clone, Debug, PartialEq)]
struct Prop {
    text: String,
    vars: BTreeSet<u32>,
}

/// What is known of the value in a register.
#[derive(Clone, Debug, PartialEq)]
enum Val {
    Whole(Term),
    Bool(Prop),
    /// A vector, by its length.
    Vector(Term),
    /// A tuple or record, by what is known of each field.
    Fields(Vec<Val>),
    /// A tagged enum variant, by its tag and what is known of each payload field.
    Variant(u32, Vec<Val>),
    Other,
}

/// A literal, with its type written out. Lean reads a number with no
/// type as a natural number, and a statement that holds only such
/// numbers as one about natural numbers, where `0 - 4` is 0: a false
/// statement about the integers is then proven.
#[path = "vc_alg.rs"]
mod alg;
use alg::*;
#[path = "vc_contract.rs"]
mod contract;

fn lit(n: i128) -> Term {
    Term {
        text: format!("({n} : Int)"),
        lit: Some(n),
        vars: BTreeSet::new(),
    }
}

fn join(a: &BTreeSet<u32>, b: &BTreeSet<u32>) -> BTreeSet<u32> {
    a.union(b).copied().collect()
}

fn fixed(text: &str) -> Prop {
    Prop {
        text: text.to_string(),
        vars: BTreeSet::new(),
    }
}

/// `a <word> b`, as in `a <= b`.
fn rel(a: &Term, word: &str, b: &Term) -> Prop {
    Prop {
        text: format!("({} {word} {})", a.text, b.text),
        vars: join(&a.vars, &b.vars),
    }
}

fn not(p: &Prop) -> Prop {
    if matches!(p.text.as_str(), "True" | "((0 : Int) = (0 : Int))") {
        return Prop {
            text: "((1 : Int) = (0 : Int))".to_string(),
            vars: BTreeSet::new(),
        };
    }
    if matches!(p.text.as_str(), "False" | "((1 : Int) = (0 : Int))") {
        return Prop {
            text: "((0 : Int) = (0 : Int))".to_string(),
            vars: BTreeSet::new(),
        };
    }
    if let Some(inner) = p
        .text
        .strip_prefix("(Not ")
        .and_then(|s| s.strip_suffix(')'))
    {
        if parens_balanced(inner) {
            return Prop {
                text: inner.to_string(),
                vars: p.vars.clone(),
            };
        }
    }
    Prop {
        text: format!("(Not {})", p.text),
        vars: p.vars.clone(),
    }
}

/// `p <word> q`, as in `p /\ q`.
fn both(p: &Prop, word: &str, q: &Prop) -> Prop {
    Prop {
        text: format!("({} {word} {})", p.text, q.text),
        vars: join(&p.vars, &q.vars),
    }
}

/// `lo <= t` and `t <= hi`.
fn within(t: &Term, lo: i128, hi: i128) -> Prop {
    both(&rel(&lit(lo), "<=", t), "/\\", &rel(t, "<=", &lit(hi)))
}

/// The type under any `secret`.
fn bare(ty: &Ty) -> &Ty {
    match ty {
        Ty::Secret(inner) => bare(inner),
        other => other,
    }
}

/// The least and greatest number of a whole type.
fn range(ty: &Ty) -> Option<(i128, i128)> {
    match bare(ty) {
        Ty::Int => Some((INT_MIN, INT_MAX)),
        Ty::Nat => Some((0, NAT_MAX)),
        _ => None,
    }
}

/// One place that can fault, or one use of a built-in with a contract.
#[derive(Clone, Debug, PartialEq)]
pub struct Goal {
    pub kind: Kind,
    /// The binders and the statement of its theorem; `None` when the
    /// walk does not state it.
    pub lean: Option<String>,
    /// What the theorem concludes, without what it takes as known.
    pub states: Option<String>,
}

/// A way to state less than a place needs. Only tests use one: with it
/// set, nothing may be taken from the proof of the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weak {
    /// An index: not that it is 0 or more.
    IndexFloor,
    /// An index: that it is at most the length, not below it.
    IndexEnd,
}

thread_local! {
    static WEAK: std::cell::Cell<Option<Weak>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with the statements of this thread weakened as `how` says.
#[doc(hidden)]
pub fn weakened<T>(how: Weak, f: impl FnOnce() -> T) -> T {
    /// Ends the weakening, also when `f` panics.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            WEAK.with(|w| w.set(None));
        }
    }
    WEAK.with(|w| w.set(Some(how)));
    let _reset = Reset;
    f()
}

/// Whether `states` is exactly "the index is 0 or more and below the
/// length": what an unchecked read or write of an element needs.
pub fn inside(states: &str) -> bool {
    let Some(rest) = states.strip_prefix("(((0 : Int) <= ") else {
        return false;
    };
    let Some((index, top)) = rest.split_once(") /\\ (") else {
        return false;
    };
    let len = top.strip_prefix(index).and_then(|r| r.strip_prefix(" < "));
    // A term is names, numbers and arithmetic: nothing that compares
    // or joins statements.
    let term = |t: &str| {
        // The `:` is that of a literal and its type.
        let plain = |c: char| c.is_ascii_alphanumeric() || " _+-*/%():".contains(c);
        !t.is_empty() && t.chars().all(plain)
    };
    let len = len.and_then(|len| len.strip_suffix("))"));
    len.is_some_and(|len| term(len) && term(index))
}

/// How a loop or block writes a register.
enum WriteKind {
    /// Every write is `SetIndex(d, d, ..)` (preserves vector length).
    KeepLen,
    /// Every write is `SetField(d, d, field, _)` (preserves untouched fields).
    KeepFields(BTreeSet<u32>),
    /// Arbitrary overwrite.
    Clobber,
}

/// The registers `ops` write, tracking vector-length and untouched-field
/// preservation across loops.
fn written(ops: &[Op], into: &mut BTreeMap<Reg, WriteKind>) {
    for op in ops {
        match op {
            Op::If(_, then, other) => {
                written(then, into);
                written(other, into);
            }
            Op::Block(body) | Op::Loop(body) => written(body, into),
            Op::For(var, _, _, body) => {
                into.insert(*var, WriteKind::Clobber);
                written(body, into);
            }
            Op::SetIndex(d, a, ..) if d == a => {
                into.entry(*d)
                    .and_modify(|k| {
                        if !matches!(k, WriteKind::KeepLen) {
                            *k = WriteKind::Clobber;
                        }
                    })
                    .or_insert(WriteKind::KeepLen);
            }
            Op::SetField(d, a, field, _) if d == a => {
                into.entry(*d)
                    .and_modify(|k| match k {
                        WriteKind::KeepFields(fields) => {
                            fields.insert(*field);
                        }
                        _ => *k = WriteKind::Clobber,
                    })
                    .or_insert_with(|| {
                        let mut s = BTreeSet::new();
                        s.insert(*field);
                        WriteKind::KeepFields(s)
                    });
            }
            other => {
                if let (Some(d), _) = crate::verify::parts(other) {
                    into.insert(d, WriteKind::Clobber);
                }
            }
        }
    }
}

fn breaks(ops: &[Op]) -> bool {
    ops.iter().any(|op| match op {
        Op::Break(_) => true,
        Op::If(_, then, other) => breaks(then) || breaks(other),
        Op::Block(body) | Op::Loop(body) | Op::For(_, _, _, body) => breaks(body),
        _ => false,
    })
}

struct Walk<'a> {
    func: &'a Func,
    types: &'a BTreeMap<String, TypeDef>,
    fns: &'a BTreeMap<String, &'a Func>,
    state: Vec<Val>,
    /// What holds where the walk is.
    facts: Vec<Prop>,
    next: u32,
    goals: Vec<Goal>,
    /// Set while the walk only gathers facts.
    quiet: bool,
    /// The unknown that stands for each size name of the function.
    sizes: BTreeMap<String, Term>,
    /// Nonlinear products `(x, y, v)` where `v = x * y`, for `rect_mul_step` bilinear bounds.
    mul_atoms: Vec<(Term, Term, Term)>,
    /// Per-`ensures` Lean proof statements collected at every `Op::Ret`.
    ensures_checks: Vec<Option<Vec<contract::SiteGoal>>>,
    /// Per-`Op::Call` `requires` Lean proof statements collected in body.
    req_checks: Vec<(String, Vec<Option<contract::SiteGoal>>)>,
}

impl Walk<'_> {
    fn var(&mut self) -> Term {
        let n = self.next;
        self.next += 1;
        Term {
            text: format!("v{n}"),
            lit: None,
            vars: BTreeSet::from([n]),
        }
    }

    fn ty(&self, reg: Reg) -> &Ty {
        self.func.regs.get(reg as usize).unwrap_or(&Ty::Bool)
    }

    /// The length the size name stands for: one unknown for each name.
    fn size(&mut self, name: &str) -> Term {
        let v = match self.sizes.get(name) {
            Some(v) => v.clone(),
            None => {
                let v = self.var();
                self.sizes.insert(name.to_string(), v.clone());
                v
            }
        };
        self.facts.push(rel(&lit(0), "<=", &v));
        v
    }

    /// Any value of the type.
    fn fresh(&mut self, ty: &Ty) -> Val {
        self.fresh_in(ty, &mut Vec::new())
    }

    fn fresh_in(&mut self, ty: &Ty, seen: &mut Vec<String>) -> Val {
        match bare(ty) {
            Ty::Int | Ty::Nat => {
                let v = self.var();
                if let Some((lo, hi)) = range(ty) {
                    self.facts.push(within(&v, lo, hi));
                }
                Val::Whole(v)
            }
            // Below its size: the checker gives the type to nothing else.
            // For `Fin 0` the two facts cannot both hold, and no run
            // that has not faulted holds a value of that type.
            Ty::Fin(size) => {
                let v = self.var();
                self.facts.push(within(&v, 0, NAT_MAX));
                let top = match size {
                    Size::Const(n) => Some(lit(i128::from(*n))),
                    Size::Param(name) => Some(self.size(name)),
                    _ => None,
                };
                if let Some(top) = top {
                    self.facts.push(rel(&v, "<", &top));
                }
                Val::Whole(v)
            }
            Ty::Bool => {
                let v = self.var();
                Val::Bool(rel(&v, "=", &lit(1)))
            }
            Ty::Vec(_, Size::Const(n)) => Val::Vector(lit(i128::from(*n))),
            Ty::Vec(_, Size::Param(name)) => Val::Vector(self.size(name)),
            Ty::Vec(..) | Ty::Str => {
                let v = self.var();
                self.facts.push(rel(&lit(0), "<=", &v));
                Val::Vector(v)
            }
            Ty::Tuple(ts) => Val::Fields(ts.iter().map(|t| self.fresh_in(t, seen)).collect()),
            Ty::Named(name, args) if !seen.iter().any(|s| s == name) => {
                if let Some(def) = self.types.get(name) {
                    if let TypeDefBody::Record(fields) = &def.body {
                        if def.params.len() == args.len() {
                            let subst: std::collections::HashMap<String, Ty> = def
                                .params
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let empty_sizes = std::collections::HashMap::new();
                            seen.push(name.clone());
                            let vals = fields
                                .iter()
                                .map(|(_, fty)| {
                                    let inst = if subst.is_empty() {
                                        fty.clone()
                                    } else {
                                        fty.subst(&subst, &empty_sizes)
                                    };
                                    self.fresh_in(&inst, seen)
                                })
                                .collect();
                            seen.pop();
                            return Val::Fields(vals);
                        }
                    }
                }
                Val::Other
            }
            _ => Val::Other,
        }
    }

    fn get(&self, reg: Reg) -> Val {
        self.state.get(reg as usize).cloned().unwrap_or(Val::Other)
    }

    fn set(&mut self, reg: Reg, val: Val) {
        let val = match val {
            Val::Whole(t) if t.text.len() > LONG => {
                let v = self.var();
                self.facts.push(rel(&v, "=", &t));
                Val::Whole(v)
            }
            other => other,
        };
        if let Some(slot) = self.state.get_mut(reg as usize) {
            *slot = val;
        }
    }

    fn unknown(&mut self, reg: Reg) {
        let ty = self.ty(reg).clone();
        let val = self.fresh(&ty);
        self.set(reg, val);
    }

    /// The number in a register, when it is tracked.
    fn whole(&self, reg: Reg) -> Option<Term> {
        match self.get(reg) {
            Val::Whole(t) => Some(t),
            _ => None,
        }
    }

    fn truth(&mut self, reg: Reg) -> Prop {
        match self.get(reg) {
            Val::Bool(p) => p,
            _ => rel(&self.var(), "=", &lit(1)),
        }
    }

    /// Records a place that can fault. Its theorem has the unknowns the
    /// statement names, and every fact that shares an unknown with it,
    /// directly or through another fact.
    pub(super) fn format_lean(&self, goal: &Prop) -> String {
        let mut vars = goal.vars.clone();
        let mut used = vec![false; self.facts.len()];
        loop {
            let before = vars.len();
            for (fact, used) in self.facts.iter().zip(&mut used) {
                if fact.vars.is_empty() || !fact.vars.is_disjoint(&vars) {
                    *used = true;
                    vars.extend(&fact.vars);
                }
            }
            if vars.len() == before {
                break;
            }
        }
        let mut text = String::new();
        if !vars.is_empty() {
            let names: Vec<String> = vars.iter().map(|v| format!("v{v}")).collect();
            let _ = write!(text, " ({} : Int)", names.join(" "));
        }
        let held = self.facts.iter().zip(&used).filter(|(_, used)| **used);
        for (n, (fact, _)) in held.enumerate() {
            let _ = write!(text, "\n    (h{n} : {})", fact.text);
        }
        let _ = write!(text, " :\n    {}", goal.text);
        text
    }

    fn site(&mut self, kind: Kind, goal: Option<Prop>) {
        if self.quiet {
            return;
        }
        let states = goal.as_ref().map(|goal| goal.text.clone());
        let lean = goal.map(|goal| self.format_lean(&goal));
        self.goals.push(Goal { kind, lean, states });
    }

    /// A place that can fault, and that what it checks holds after it.
    fn checked(&mut self, kind: Kind, goal: Option<Prop>) {
        self.site(kind, goal.clone());
        if let Some(goal) = goal {
            self.facts.push(goal);
        }
    }

    /// `a op b` on whole numbers, into `dst`.
    fn arith(&mut self, dst: Reg, op: BinOp, a: Reg, b: Reg) {
        let kind = match op {
            BinOp::Add => Kind::Add,
            BinOp::Sub => Kind::Sub,
            BinOp::Mul => Kind::Mul,
            BinOp::Div => Kind::Div,
            _ => Kind::Rem,
        };
        let Some((lo, hi)) = range(self.ty(dst)) else {
            // On floats nothing can fault. On a vector of whole numbers
            // each element can: the place is counted, and its theorem
            // is not stated.
            if crate::oblige::whole(self.ty(dst)) {
                self.site(kind, None);
            }
            match (self.get(a), self.get(b), bare(self.ty(dst))) {
                (Val::Vector(na), Val::Vector(nb), Ty::Vec(..)) if na.text == nb.text => {
                    self.set(dst, Val::Vector(na));
                }
                _ => self.unknown(dst),
            }
            return;
        };
        let (Some(x), Some(y)) = (self.whole(a), self.whole(b)) else {
            self.site(kind, None);
            self.unknown(dst);
            return;
        };
        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let (word, value) = match op {
                    BinOp::Add => ("+", x.lit.zip(y.lit).and_then(|(p, q)| p.checked_add(q))),
                    BinOp::Sub => (
                        "-",
                        if x.text == y.text {
                            Some(0)
                        } else {
                            x.lit.zip(y.lit).and_then(|(p, q)| p.checked_sub(q))
                        },
                    ),
                    _ => ("*", x.lit.zip(y.lit).and_then(|(p, q)| p.checked_mul(q))),
                };
                let result = Term {
                    text: format!("({} {word} {})", x.text, y.text),
                    lit: None,
                    vars: join(&x.vars, &y.vars),
                };
                self.checked(kind, Some(within(&result, lo, hi)));
                let identity = match op {
                    BinOp::Add if y.lit == Some(0) => Some(x.clone()),
                    BinOp::Add if x.lit == Some(0) => Some(y.clone()),
                    BinOp::Add
                        if y.text == format!("((0 : Int) - {})", x.text)
                            || x.text == format!("((0 : Int) - {})", y.text) =>
                    {
                        Some(lit(0))
                    }
                    BinOp::Add => cancel_bin(&x, "-", &y)
                        .or_else(|| cancel_bin(&y, "-", &x))
                        .or_else(|| combine_const_offset(&x, 1, &y))
                        .or_else(|| combine_const_offset(&y, 1, &x))
                        .or_else(|| combine_like_terms(&x, 1, &y))
                        .or_else(|| {
                            let inner = strip_neg(&y)?;
                            cancel_bin(&x, "+", &inner)
                                .or_else(|| cancel_bin_left(&x, "+", &inner))
                                .or_else(|| {
                                    Some(Term {
                                        text: format!("({} - {})", x.text, inner.text),
                                        lit: None,
                                        vars: join(&x.vars, &inner.vars),
                                    })
                                })
                        })
                        .or_else(|| {
                            let inner = strip_neg(&x)?;
                            cancel_bin(&y, "+", &inner).or_else(|| cancel_bin_left(&y, "+", &inner))
                        }),
                    BinOp::Sub if y.lit == Some(0) => Some(x.clone()),
                    BinOp::Sub if x.lit == Some(0) => Some(canonical_neg(&y)),
                    BinOp::Sub => cancel_bin(&x, "+", &y)
                        .or_else(|| cancel_bin_left(&x, "+", &y))
                        .or_else(|| cancel_bin_left(&y, "-", &x))
                        .or_else(|| {
                            cancel_bin_left(&y, "+", &x)
                                .or_else(|| cancel_bin(&y, "+", &x))
                                .map(|inner| canonical_neg(&inner))
                        })
                        .or_else(|| combine_const_offset(&x, -1, &y))
                        .or_else(|| combine_like_terms(&x, -1, &y))
                        .or_else(|| {
                            let inner = strip_neg(&y)?;
                            cancel_bin(&x, "-", &inner).or_else(|| {
                                Some(Term {
                                    text: format!("({} + {})", x.text, inner.text),
                                    lit: None,
                                    vars: join(&x.vars, &inner.vars),
                                })
                            })
                        }),
                    BinOp::Mul if x.lit == Some(0) || y.lit == Some(0) => Some(lit(0)),
                    BinOp::Mul if y.lit == Some(1) => Some(x.clone()),
                    BinOp::Mul if x.lit == Some(1) => Some(y.clone()),
                    BinOp::Mul if y.lit == Some(-1) => Some(canonical_neg(&x)),
                    BinOp::Mul if x.lit == Some(-1) => Some(canonical_neg(&y)),
                    BinOp::Mul => combine_const_mul(&x, &y)
                        .or_else(|| combine_const_mul(&y, &x))
                        .or_else(|| {
                            let inner = strip_neg(&x)?;
                            let neg_c = y.lit?.checked_neg()?;
                            (neg_c > 0).then(|| Term {
                                text: format!("({} * ({neg_c} : Int))", inner.text),
                                lit: None,
                                vars: inner.vars,
                            })
                        })
                        .or_else(|| {
                            let inner = strip_neg(&y)?;
                            let neg_c = x.lit?.checked_neg()?;
                            (neg_c > 0).then(|| Term {
                                text: format!("({} * ({neg_c} : Int))", inner.text),
                                lit: None,
                                vars: inner.vars,
                            })
                        }),
                    _ => None,
                };
                // A product of two unknowns is given a name: the
                // statements stay linear.
                let linear = op != BinOp::Mul || x.lit.is_some() || y.lit.is_some();
                match (value, identity) {
                    (Some(n), _) => self.set(dst, Val::Whole(lit(n))),
                    (None, Some(simp)) => self.set(dst, Val::Whole(simp)),
                    (None, None) if linear => self.set(dst, Val::Whole(result)),
                    (None, None) => {
                        let v = self.var();
                        self.facts.push(rel(&v, "=", &result));
                        if op == BinOp::Mul {
                            let zero = lit(0);
                            if x.text == y.text {
                                self.facts.push(rel(&zero, "<=", &v));
                            } else {
                                let nonneg =
                                    both(&rel(&zero, "<=", &x), r"/\", &rel(&zero, "<=", &y));
                                self.facts
                                    .push(both(&not(&nonneg), r"\/", &rel(&zero, "<=", &v)));
                                let pos = both(&rel(&zero, "<", &x), r"/\", &rel(&zero, "<", &y));
                                self.facts
                                    .push(both(&not(&pos), r"\/", &rel(&zero, "<", &v)));
                                let neg_pos =
                                    both(&rel(&x, "<", &zero), r"/\", &rel(&y, "<", &zero));
                                self.facts
                                    .push(both(&not(&neg_pos), r"\/", &rel(&zero, "<", &v)));
                                let mix1 = both(&rel(&x, "<", &zero), r"/\", &rel(&zero, "<", &y));
                                self.facts
                                    .push(both(&not(&mix1), r"\/", &rel(&v, "<", &zero)));
                                let mix2 = both(&rel(&zero, "<", &x), r"/\", &rel(&y, "<", &zero));
                                self.facts
                                    .push(both(&not(&mix2), r"\/", &rel(&v, "<", &zero)));
                            }
                            let add_step = |facts: &mut Vec<Prop>,
                                            i_t: &Term,
                                            r_t: &Term,
                                            c_t: &Term,
                                            ic: &Term,
                                            rc: &Term| {
                                let zero = lit(0);
                                let cond = both(
                                    &rel(&zero, "<=", i_t),
                                    r"/\",
                                    &both(&rel(i_t, "<", r_t), r"/\", &rel(&zero, "<=", c_t)),
                                );
                                let ic_plus_c = Term {
                                    text: format!("({} + {})", ic.text, c_t.text),
                                    lit: None,
                                    vars: join(&ic.vars, &c_t.vars),
                                };
                                let concl =
                                    both(&rel(&zero, "<=", ic), r"/\", &rel(&ic_plus_c, "<=", rc));
                                facts.push(both(&not(&cond), r"\/", &concl));
                            };
                            for (px, py, pv) in &self.mul_atoms {
                                if x.text == px.text && y.text != py.text {
                                    add_step(&mut self.facts, &y, py, &x, &v, pv);
                                    add_step(&mut self.facts, py, &y, &x, pv, &v);
                                } else if x.text == py.text && y.text != px.text {
                                    add_step(&mut self.facts, &y, px, &x, &v, pv);
                                    add_step(&mut self.facts, px, &y, &x, pv, &v);
                                } else if y.text == px.text && x.text != py.text {
                                    add_step(&mut self.facts, &x, py, &y, &v, pv);
                                    add_step(&mut self.facts, py, &x, &y, pv, &v);
                                } else if y.text == py.text && x.text != px.text {
                                    add_step(&mut self.facts, &x, px, &y, &v, pv);
                                    add_step(&mut self.facts, px, &x, &y, pv, &v);
                                }
                            }
                            self.mul_atoms.push((x.clone(), y.clone(), v.clone()));
                        }
                        self.set(dst, Val::Whole(v));
                    }
                }
            }
            _ => self.divided(dst, kind, &x, &y, lo),
        }
    }

    /// `x / y` or `x % y` into `dst`: the divisor is not zero, and for an
    /// `Int` the operands are not the least `Int` and -1.
    fn divided(&mut self, dst: Reg, kind: Kind, x: &Term, y: &Term, lo: i128) {
        let nonzero = not(&rel(y, "=", &lit(0)));
        let goal = if lo < 0 {
            let edge = both(&rel(x, "=", &lit(INT_MIN)), "/\\", &rel(y, "=", &lit(-1)));
            both(&nonzero, "/\\", &not(&edge))
        } else {
            nonzero
        };
        self.checked(kind, Some(goal));
        if let (Some(xv), Some(yv)) = (x.lit, y.lit) {
            if yv != 0 && !(lo < 0 && xv == INT_MIN && yv == -1) {
                let val = if kind == Kind::Div { xv / yv } else { xv % yv };
                self.set(dst, Val::Whole(lit(val)));
                return;
            }
        }
        if y.lit == Some(1) {
            self.set(
                dst,
                Val::Whole(if kind == Kind::Div { x.clone() } else { lit(0) }),
            );
            return;
        }
        if lo < 0 && y.lit == Some(-1) {
            let val = if kind == Kind::Rem {
                lit(0)
            } else {
                canonical_neg(x)
            };
            self.set(dst, Val::Whole(val));
            return;
        }
        if x.lit == Some(0) {
            self.set(dst, Val::Whole(lit(0)));
            return;
        }
        if x.text == y.text {
            self.set(dst, Val::Whole(lit(if kind == Kind::Div { 1 } else { 0 })));
            return;
        }
        if let Some(q) = cancel_bin(x, "*", y).or_else(|| cancel_bin_left(x, "*", y)) {
            self.set(dst, Val::Whole(if kind == Kind::Div { q } else { lit(0) }));
            return;
        }
        if lo < 0 {
            if let Some(inner) = strip_neg(x) {
                if inner.text == y.text {
                    self.set(dst, Val::Whole(lit(if kind == Kind::Div { -1 } else { 0 })));
                    return;
                }
                if let Some(q) =
                    cancel_bin(&inner, "*", y).or_else(|| cancel_bin_left(&inner, "*", y))
                {
                    self.set(
                        dst,
                        Val::Whole(if kind == Kind::Div {
                            canonical_neg(&q)
                        } else {
                            lit(0)
                        }),
                    );
                    return;
                }
            }
            if let Some(inner) = strip_neg(y) {
                if inner.text == x.text {
                    self.set(dst, Val::Whole(lit(if kind == Kind::Div { -1 } else { 0 })));
                    return;
                }
                if let Some(q) =
                    cancel_bin(x, "*", &inner).or_else(|| cancel_bin_left(x, "*", &inner))
                {
                    self.set(
                        dst,
                        Val::Whole(if kind == Kind::Div {
                            canonical_neg(&q)
                        } else {
                            lit(0)
                        }),
                    );
                    return;
                }
            }
        }
        self.unknown(dst);
        if lo == 0 {
            // For unsigned `Nat`, if `self.checked` did not fault then `y > 0`,
            // so `0 <= x % y < y` and `0 <= x / y <= x` hold for ANY symbolic `y` (e.g. `buf.len`).
            if let Some(r) = self.whole(dst) {
                let zero = lit(0);
                self.facts.push(rel(&zero, "<=", &r));
                self.facts.push(rel(&r, "<=", x));
                if kind == Kind::Rem {
                    self.facts.push(rel(&r, "<", y));
                } else if let Some(k) = y.lit.filter(|k| *k >= 1) {
                    let kr = Term {
                        text: format!("({k} * {})", r.text),
                        lit: None,
                        vars: r.vars.clone(),
                    };
                    let hi = Term {
                        text: format!("({} + ({} : Int))", kr.text, k - 1),
                        lit: None,
                        vars: r.vars.clone(),
                    };
                    self.facts.push(rel(&kr, "<=", x));
                    self.facts.push(rel(x, "<=", &hi));
                }
                return;
            }
        }
        let Some(r) = self.whole(dst) else {
            return;
        };
        if kind == Kind::Rem && y.lit.is_none() {
            let zero = lit(0);
            let pos = both(&rel(&zero, "<=", x), r"/\", &rel(&zero, "<", y));
            let range_ok = both(&rel(&zero, "<=", &r), r"/\", &rel(&r, "<", y));
            self.facts.push(both(&not(&pos), r"\/", &range_ok));
            self.facts.push(both(&not(&pos), r"\/", &rel(&r, "<=", x)));
            return;
        }
        if kind == Kind::Div && y.lit.is_none() {
            let zero = lit(0);
            let one = lit(1);
            let pos = both(&rel(&zero, "<=", x), r"/\", &rel(&zero, "<", y));
            let range_ok = both(&rel(&zero, "<=", &r), r"/\", &rel(&r, "<=", x));
            self.facts.push(both(&not(&pos), r"\/", &range_ok));
            let ge_den = both(&rel(&zero, "<", y), r"/\", &rel(y, "<=", x));
            self.facts
                .push(both(&not(&ge_den), r"\/", &rel(&one, "<=", &r)));
            return;
        }

        let Some(k) = y.lit.filter(|k| *k >= 1) else {
            return;
        };
        let zero = lit(0);
        let up = rel(&zero, "<=", x);
        let down = rel(x, "<=", &zero);
        let (when_up, when_down) = if kind == Kind::Div {
            let kr = Term {
                text: format!("({k} * {})", r.text),
                lit: None,
                vars: r.vars.clone(),
            };
            let hi = Term {
                text: format!("({} + ({} : Int))", kr.text, k - 1),
                lit: None,
                vars: r.vars.clone(),
            };
            let lo_neg = Term {
                text: format!("({} - ({} : Int))", kr.text, k - 1),
                lit: None,
                vars: r.vars.clone(),
            };
            let up_bounds = both(
                &both(&rel(&zero, "<=", &r), "/\\", &rel(&r, "<=", x)),
                "/\\",
                &both(&rel(&kr, "<=", x), "/\\", &rel(x, "<=", &hi)),
            );
            let down_bounds = both(
                &both(&rel(x, "<=", &r), "/\\", &rel(&r, "<=", &zero)),
                "/\\",
                &both(&rel(&lo_neg, "<=", x), "/\\", &rel(x, "<=", &kr)),
            );
            (up_bounds, down_bounds)
        } else {
            self.facts
                .push(both(&rel(&lit(-k), "<", &r), "/\\", &rel(&r, "<", &lit(k))));
            (rel(&zero, "<=", &r), rel(&r, "<=", &zero))
        };
        self.facts.push(both(&not(&up), "\\/", &when_up));
        self.facts.push(both(&not(&down), "\\/", &when_down));
    }

    fn compared(&mut self, dst: Reg, op: BinOp, a: Reg, b: Reg) {
        let same = bare(self.ty(a)) == bare(self.ty(b));
        let val = match (self.get(a), self.get(b)) {
            (Val::Whole(x), Val::Whole(y)) if same => {
                let p = if let (Some(xv), Some(yv)) = (x.lit, y.lit) {
                    let b = match op {
                        BinOp::Eq => Some(xv == yv),
                        BinOp::Ne => Some(xv != yv),
                        BinOp::Lt => Some(xv < yv),
                        BinOp::Le => Some(xv <= yv),
                        BinOp::Gt => Some(xv > yv),
                        BinOp::Ge => Some(xv >= yv),
                        _ => None,
                    };
                    b.map(|t| Prop {
                        text: if t {
                            "((0 : Int) = (0 : Int))"
                        } else {
                            "((1 : Int) = (0 : Int))"
                        }
                        .to_string(),
                        vars: BTreeSet::new(),
                    })
                } else if x.text == y.text {
                    let b = match op {
                        BinOp::Eq | BinOp::Le | BinOp::Ge => Some(true),
                        BinOp::Ne | BinOp::Lt | BinOp::Gt => Some(false),
                        _ => None,
                    };
                    b.map(|t| Prop {
                        text: if t {
                            "((0 : Int) = (0 : Int))"
                        } else {
                            "((1 : Int) = (0 : Int))"
                        }
                        .to_string(),
                        vars: BTreeSet::new(),
                    })
                } else if let Some(taut) = range(self.ty(a)).and_then(|(lo, hi)| {
                    if y.lit == Some(lo) || x.lit == Some(hi) {
                        match op {
                            BinOp::Ge => Some(true),
                            BinOp::Lt => Some(false),
                            _ => None,
                        }
                    } else if y.lit == Some(hi) || x.lit == Some(lo) {
                        match op {
                            BinOp::Le => Some(true),
                            BinOp::Gt => Some(false),
                            _ => None,
                        }
                    } else {
                        None
                    }
                }) {
                    Some(Prop {
                        text: if taut {
                            "((0 : Int) = (0 : Int))"
                        } else {
                            "((1 : Int) = (0 : Int))"
                        }
                        .to_string(),
                        vars: BTreeSet::new(),
                    })
                } else {
                    match op {
                        BinOp::Eq => Some(rel(&x, "=", &y)),
                        BinOp::Ne => Some(not(&rel(&x, "=", &y))),
                        BinOp::Lt => Some(rel(&x, "<", &y)),
                        BinOp::Le => Some(rel(&x, "<=", &y)),
                        BinOp::Gt => Some(rel(&y, "<", &x)),
                        BinOp::Ge => Some(rel(&y, "<=", &x)),
                        _ => None,
                    }
                };
                match p {
                    Some(p) => Val::Bool(p),
                    None => self.fresh(&Ty::Bool),
                }
            }
            (Val::Bool(p), Val::Bool(q)) if matches!(op, BinOp::Eq | BinOp::Ne) => {
                let is_t = |x: &Prop| matches!(x.text.as_str(), "True" | "((0 : Int) = (0 : Int))");
                let is_f =
                    |x: &Prop| matches!(x.text.as_str(), "False" | "((1 : Int) = (0 : Int))");
                let eq = op == BinOp::Eq;
                let res = if p.text == q.text {
                    Prop {
                        text: if eq {
                            "((0 : Int) = (0 : Int))"
                        } else {
                            "((1 : Int) = (0 : Int))"
                        }
                        .to_string(),
                        vars: BTreeSet::new(),
                    }
                } else if is_t(&q) {
                    if eq {
                        p
                    } else {
                        not(&p)
                    }
                } else if is_f(&q) {
                    if eq {
                        not(&p)
                    } else {
                        p
                    }
                } else if is_t(&p) {
                    if eq {
                        q
                    } else {
                        not(&q)
                    }
                } else if is_f(&p) {
                    if eq {
                        not(&q)
                    } else {
                        q
                    }
                } else if eq {
                    both(&p, "<->", &q)
                } else {
                    not(&both(&p, "<->", &q))
                };
                Val::Bool(res)
            }
            (Val::Variant(ta, _), Val::Variant(tb, _)) if ta != tb => match op {
                BinOp::Eq => Val::Bool(Prop {
                    text: "((1 : Int) = (0 : Int))".to_string(),
                    vars: BTreeSet::new(),
                }),
                BinOp::Ne => Val::Bool(Prop {
                    text: "((0 : Int) = (0 : Int))".to_string(),
                    vars: BTreeSet::new(),
                }),
                _ => self.fresh(&Ty::Bool),
            },
            (Val::Variant(ta, fa), Val::Variant(tb, fb))
                if ta == tb && fa.len() == fb.len() && matches!(op, BinOp::Eq | BinOp::Ne) =>
            {
                match fields_eq_prop(&fa, &fb) {
                    Some(eq_p) => Val::Bool(if op == BinOp::Eq { eq_p } else { not(&eq_p) }),
                    None => self.fresh(&Ty::Bool),
                }
            }
            (Val::Fields(fa), Val::Fields(fb))
                if same && fa.len() == fb.len() && matches!(op, BinOp::Eq | BinOp::Ne) =>
            {
                match fields_eq_prop(&fa, &fb) {
                    Some(eq_p) => Val::Bool(if op == BinOp::Eq { eq_p } else { not(&eq_p) }),
                    None => self.fresh(&Ty::Bool),
                }
            }
            (Val::Vector(x), Val::Vector(y)) => match (x.lit, y.lit, op) {
                (Some(xl), Some(yl), BinOp::Eq) if xl != yl => Val::Bool(Prop {
                    text: "((1 : Int) = (0 : Int))".to_string(),
                    vars: BTreeSet::new(),
                }),
                (Some(xl), Some(yl), BinOp::Ne) if xl != yl => Val::Bool(Prop {
                    text: "((0 : Int) = (0 : Int))".to_string(),
                    vars: BTreeSet::new(),
                }),
                _ => self.fresh(&Ty::Bool),
            },
            _ => self.fresh(&Ty::Bool),
        };
        self.set(dst, val);
    }

    /// The index `i` is inside the vector in `a`.
    fn indexed(&mut self, a: Reg, i: Reg) {
        let goal = match (self.get(a), self.whole(i)) {
            (Val::Vector(len), Some(at)) => {
                let weak = WEAK.with(std::cell::Cell::get);
                let word = if weak == Some(Weak::IndexEnd) {
                    "<="
                } else {
                    "<"
                };
                let top = rel(&at, word, &len);
                if weak == Some(Weak::IndexFloor) {
                    Some(top)
                } else {
                    Some(both(&rel(&lit(0), "<=", &at), "/\\", &top))
                }
            }
            _ => None,
        };
        self.checked(Kind::Index, goal);
    }

    fn builtin(&mut self, name: &str) {
        if crate::prelude::APRENDER.iter().any(|e| e.name == name) {
            self.site(Kind::Prim, None);
        }
    }

    /// Gives every register `ops` write any value of its type.
    fn forget(&mut self, regs: &BTreeMap<Reg, WriteKind>) {
        for (reg, kind) in regs {
            match (kind, self.get(*reg)) {
                (WriteKind::KeepLen, Val::Vector(_)) => continue,
                (WriteKind::KeepFields(mutated), Val::Fields(fields)) => {
                    let kept = fields
                        .into_iter()
                        .enumerate()
                        .map(|(i, v)| {
                            if mutated.contains(&(i as u32)) {
                                Val::Other
                            } else {
                                v
                            }
                        })
                        .collect();
                    self.set(*reg, Val::Fields(kept));
                    continue;
                }
                _ => self.unknown(*reg),
            }
        }
    }

    /// Walks `ops`; whether the end of them is reached.
    fn ops(&mut self, ops: &[Op]) -> bool {
        let mut reached = true;
        for op in ops {
            if !self.op(op) && reached {
                reached = false;
                // What follows does not run. Its places are still
                // counted, and anything holds of them.
                self.facts.push(fixed("False"));
            }
        }
        reached
    }

    fn branch(&mut self, cond: Reg, then: &[Op], other: &[Op]) -> bool {
        let c = self.truth(cond);
        let before = self.state.clone();
        let base = self.facts.len();
        self.facts.push(c.clone());
        let then_ends = self.ops(then);
        let then_state = std::mem::replace(&mut self.state, before.clone());
        let then_facts = self.facts.split_off(base);
        self.facts.push(not(&c));
        let other_ends = self.ops(other);
        match (then_ends, other_ends) {
            // What the branch that goes on left holds from here.
            (false, true) => return true,
            (true, false) => {
                self.facts.truncate(base);
                self.facts.extend(then_facts);
                self.state = then_state;
                return true;
            }
            (false, false) => {
                self.facts.truncate(base);
                self.state = before;
                return false;
            }
            (true, true) => {}
        }
        let other_state = std::mem::replace(&mut self.state, before);
        self.facts.truncate(base);
        for (reg, (t, o)) in then_state.into_iter().zip(other_state).enumerate() {
            if t == o {
                self.state[reg] = t;
                continue;
            }
            let reg = reg as Reg;
            let joined = self.join_val(&c, t, o);
            if matches!(joined, Val::Other) {
                self.unknown(reg);
            } else {
                self.set(reg, joined);
            }
        }
        true
    }

    /// Recursively joins two symbolic values across an `if` branch with condition `c`.
    fn join_val(&mut self, c: &Prop, t: Val, o: Val) -> Val {
        if t == o {
            return t;
        }
        if matches!(c.text.as_str(), "True" | "((0 : Int) = (0 : Int))") {
            return t;
        }
        if matches!(c.text.as_str(), "False" | "((1 : Int) = (0 : Int))") {
            return o;
        }
        match (t, o) {
            (Val::Bool(p), Val::Bool(q)) => {
                let p_true = matches!(p.text.as_str(), "True" | "((0 : Int) = (0 : Int))");
                let p_false = matches!(p.text.as_str(), "False" | "((1 : Int) = (0 : Int))");
                let q_true = matches!(q.text.as_str(), "True" | "((0 : Int) = (0 : Int))");
                let q_false = matches!(q.text.as_str(), "False" | "((1 : Int) = (0 : Int))");
                if q_false || q.text == c.text {
                    Val::Bool(both(c, r"/\", &p))
                } else if p_true || p.text == c.text {
                    Val::Bool(both(c, r"\/", &q))
                } else if p_false {
                    Val::Bool(both(&not(c), r"/\", &q))
                } else if q_true {
                    Val::Bool(both(&not(c), r"\/", &p))
                } else {
                    let lp = both(c, r"/\", &p);
                    let rq = both(&not(c), r"/\", &q);
                    Val::Bool(both(&lp, r"\/", &rq))
                }
            }
            (Val::Whole(x), Val::Whole(y)) => {
                let v = self.var();
                self.facts.push(both(&not(c), r"\/", &rel(&v, "=", &x)));
                self.facts.push(both(c, r"\/", &rel(&v, "=", &y)));
                Val::Whole(v)
            }
            (Val::Vector(x), Val::Vector(y)) => {
                let v = self.var();
                self.facts.push(both(&not(c), r"\/", &rel(&v, "=", &x)));
                self.facts.push(both(c, r"\/", &rel(&v, "=", &y)));
                Val::Vector(v)
            }
            (Val::Fields(ts), Val::Fields(os)) if ts.len() == os.len() => {
                let joined = ts
                    .into_iter()
                    .zip(os)
                    .map(|(tf, of)| self.join_val(c, tf, of))
                    .collect();
                Val::Fields(joined)
            }
            (Val::Variant(tt, ts), Val::Variant(ot, os)) if tt == ot && ts.len() == os.len() => {
                let joined = ts
                    .into_iter()
                    .zip(os)
                    .map(|(tf, of)| self.join_val(c, tf, of))
                    .collect();
                Val::Variant(tt, joined)
            }
            _ => Val::Other,
        }
    }

    fn counted(&mut self, var: Reg, lo: Reg, hi: Reg, body: &[Op]) {
        let mut regs = BTreeMap::new();
        written(body, &mut regs);
        let (low, high) = (self.whole(lo), self.whole(hi));
        if let (Some(l), Some(h)) = (&low, &high) {
            let zero_trip =
                l.text == h.text || matches!((l.lit, h.lit), (Some(lv), Some(hv)) if lv >= hv);
            if zero_trip {
                // Zero-trip loop: body never executes at runtime. Still walk body under
                // `False` so all obligation sites are counted, then restore exact state.
                let saved_state = self.state.clone();
                let base = self.facts.len();
                self.facts.push(fixed("False"));
                self.ops(body);
                self.facts.truncate(base);
                self.state = saved_state;
                return;
            }
        }
        let steady = !regs.contains_key(&var) && !regs.contains_key(&hi);
        let same =
            bare(self.ty(lo)) == bare(self.ty(var)) && bare(self.ty(hi)) == bare(self.ty(var));
        regs.insert(var, WriteKind::Clobber);
        let base = self.facts.len();
        self.forget(&regs);
        if let (true, true, Some(low), Some(high), Some(i)) =
            (steady, same, low, high, self.whole(var))
        {
            self.facts
                .push(both(&rel(&low, "<=", &i), "/\\", &rel(&i, "<", &high)));
        }
        self.ops(body);
        self.facts.truncate(base);
        self.forget(&regs);
    }

    /// `-a` into `dst`.
    fn negated(&mut self, dst: Reg, a: Reg) {
        match (range(self.ty(dst)), self.whole(a)) {
            (Some((lo, hi)), Some(x)) if lo < 0 => {
                let neg_lit = x
                    .lit
                    .and_then(|n| n.checked_neg())
                    .filter(|n| *n >= lo && *n <= hi);
                let result = if let Some(n) = neg_lit {
                    lit(n)
                } else {
                    canonical_neg(&x)
                };
                self.checked(Kind::Neg, Some(within(&result, lo, hi)));
                self.set(dst, Val::Whole(result));
            }
            (Some(_), _) => {
                self.site(Kind::Neg, None);
                self.unknown(dst);
            }
            (None, _) => {
                if crate::oblige::whole(self.ty(dst)) {
                    self.site(Kind::Neg, None);
                }
                match (self.get(a), bare(self.ty(dst))) {
                    (Val::Vector(n), Ty::Vec(..)) => self.set(dst, Val::Vector(n)),
                    _ => self.unknown(dst),
                }
            }
        }
    }

    /// A call of the built-in `name` into `dst`.
    fn called(&mut self, dst: Reg, name: &str, args: &[Reg]) {
        self.builtin(name);
        match (name, args) {
            ("fin", [a, i]) => {
                self.indexed(*a, *i);
                self.kept(dst, *i);
                if let (Val::Vector(len), Some(x)) = (self.get(*a), self.whole(dst)) {
                    self.facts.push(rel(&lit(0), "<=", &x));
                    self.facts.push(rel(&x, "<", &len));
                }
                return;
            }
            ("nat", [i]) => return self.kept(dst, *i),
            _ => {}
        }
        let length = match (name, args) {
            ("zeros", [n]) | ("fill", [n, _]) => self.whole(*n),
            ("threefry", [_, _]) | ("threefry_f64", [_, _]) => Some(lit(4)),
            ("map", [_, xs]) => match self.get(*xs) {
                Val::Vector(n) => Some(n),
                _ => None,
            },
            _ => None,
        };
        match (length, bare(self.ty(dst))) {
            (Some(n), Ty::Vec(..)) => self.set(dst, Val::Vector(n)),
            _ => self.unknown(dst),
        }
    }

    /// `dst` is the whole number in `a`, under another type.
    fn kept(&mut self, dst: Reg, a: Reg) {
        match self.whole(a) {
            Some(x) => self.set(dst, Val::Whole(x)),
            None => self.unknown(dst),
        }
    }

    /// A `loop`, which runs `body` again and again, or a `block` that a
    /// `break` leaves.
    fn left(&mut self, body: &[Op], again: bool) {
        let mut regs = BTreeMap::new();
        written(body, &mut regs);
        let base = self.facts.len();
        if again {
            self.forget(&regs);
        }
        self.ops(body);
        self.facts.truncate(base);
        self.forget(&regs);
    }

    /// Walks one operation; whether the one after it is reached.
    fn op(&mut self, op: &Op) -> bool {
        match op {
            Op::Const(d, Const::Int(n)) => self.set(*d, Val::Whole(lit(i128::from(*n)))),
            Op::Const(d, Const::Nat(n)) => self.set(*d, Val::Whole(lit(i128::from(*n)))),
            Op::Const(d, Const::Str(s)) => self.set(*d, Val::Vector(lit(s.len() as i128))),
            Op::Const(d, Const::Bool(b)) => {
                let text = if *b { "True" } else { "False" };
                self.set(*d, Val::Bool(fixed(text)));
            }
            Op::Move(d, a) if bare(self.ty(*d)) == bare(self.ty(*a)) => {
                let val = self.get(*a);
                self.set(*d, val);
            }
            Op::Move(d, a) => match (self.get(*a), bare(self.ty(*d)), bare(self.ty(*a))) {
                (Val::Vector(len), Ty::Vec(ed, _), Ty::Vec(ea, _)) if ed == ea => {
                    self.set(*d, Val::Vector(len));
                }
                _ => self.unknown(*d),
            },
            Op::Bin(d, op, a, b) => match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                    self.arith(*d, *op, *a, *b);
                }
                _ => self.compared(*d, *op, *a, *b),
            },
            Op::Un(d, UnOp::Neg, a) => self.negated(*d, *a),
            Op::Un(d, UnOp::Not, a) => {
                let p = self.truth(*a);
                self.set(*d, Val::Bool(not(&p)));
            }
            Op::Len(d, a) => match (self.get(*a), range(self.ty(*d))) {
                (Val::Vector(len), Some(_)) => self.set(*d, Val::Whole(len)),
                _ => self.unknown(*d),
            },
            Op::Index(d, a, i) => {
                self.indexed(*a, *i);
                if matches!(bare(self.ty(*a)), Ty::Str) {
                    let v = self.var();
                    self.facts.push(within(&v, 0, 255));
                    self.set(*d, Val::Whole(v));
                } else {
                    self.unknown(*d);
                }
            }
            Op::SetIndex(d, a, i, _) => {
                self.indexed(*a, *i);
                match self.get(*a) {
                    Val::Vector(len) => self.set(*d, Val::Vector(len)),
                    _ => self.unknown(*d),
                }
            }
            Op::List(d, items) if matches!(bare(self.ty(*d)), Ty::Vec(..)) => {
                self.set(*d, Val::Vector(lit(items.len() as i128)));
            }
            Op::Tuple(d, items) | Op::Record(d, items) => {
                let fs = items.iter().map(|r| self.get(*r)).collect();
                self.set(*d, Val::Fields(fs));
            }
            Op::Get(d, a, idx) => match self.get(*a) {
                Val::Fields(mut fs) if (*idx as usize) < fs.len() => {
                    let v = fs.swap_remove(*idx as usize);
                    if matches!(v, Val::Other) {
                        self.unknown(*d);
                    } else {
                        self.set(*d, v);
                    }
                }
                _ => self.unknown(*d),
            },
            Op::SetField(d, a, idx, val) => match self.get(*a) {
                Val::Fields(mut fs) if (*idx as usize) < fs.len() => {
                    fs[*idx as usize] = self.get(*val);
                    self.set(*d, Val::Fields(fs));
                }
                _ => self.unknown(*d),
            },
            Op::Variant(d, tag, items) => {
                let fs = items.iter().map(|r| self.get(*r)).collect();
                self.set(*d, Val::Variant(*tag, fs));
            }
            Op::IsVariant(d, a, tag) => match self.get(*a) {
                Val::Variant(t, _) => {
                    let p = Prop {
                        text: if t == *tag {
                            "((0 : Int) = (0 : Int))"
                        } else {
                            "((1 : Int) = (0 : Int))"
                        }
                        .to_string(),
                        vars: BTreeSet::new(),
                    };
                    self.set(*d, Val::Bool(p));
                }
                _ => self.unknown(*d),
            },
            Op::Payload(d, a, tag, idx) => match self.get(*a) {
                Val::Variant(t, mut fs) if t == *tag && (*idx as usize) < fs.len() => {
                    let v = fs.swap_remove(*idx as usize);
                    if matches!(v, Val::Other) {
                        self.unknown(*d);
                    } else {
                        self.set(*d, v);
                    }
                }
                _ => self.unknown(*d),
            },
            Op::Prim(d, name, args) => self.called(*d, name, args),
            Op::PrimRef(d, name) => {
                self.builtin(name);
                self.unknown(*d);
            }
            Op::If(c, then, other) => return self.branch(*c, then, other),
            Op::Block(body) if !breaks(body) => return self.ops(body),
            Op::Block(body) => self.left(body, false),
            Op::Loop(body) => self.left(body, true),
            Op::For(var, lo, hi, body) => self.counted(*var, *lo, *hi, body),
            Op::Call(d, callee_name, args) => {
                if let Some(&callee) = self.fns.get(callee_name.as_str()) {
                    self.record_requires(callee, args);
                }
                self.unknown(*d);
                if let Some(&callee) = self.fns.get(callee_name.as_str()) {
                    if !callee.ensures.is_empty() && callee.params.len() == args.len() {
                        if let Some(res_reg) = callee.result {
                            let mut body_writes = BTreeMap::new();
                            written(&callee.body, &mut body_writes);
                            let params_immutable =
                                callee.params.iter().all(|p| !body_writes.contains_key(p));
                            if params_immutable {
                                let empty_fns = BTreeMap::new();
                                let mut sub = Walk {
                                    func: callee,
                                    types: self.types,
                                    fns: &empty_fns,
                                    state: vec![Val::Other; callee.regs.len()],
                                    facts: Vec::new(),
                                    next: self.next,
                                    goals: Vec::new(),
                                    quiet: true,
                                    sizes: BTreeMap::new(),
                                    mul_atoms: Vec::new(),
                                    ensures_checks: Vec::new(),
                                    req_checks: Vec::new(),
                                };
                                for (p, a) in callee.params.iter().zip(args.iter()) {
                                    let av = self.get(*a);
                                    if matches!(av, Val::Other) {
                                        sub.unknown(*p);
                                    } else {
                                        sub.set(*p, av);
                                    }
                                }
                                let dv = self.get(*d);
                                if matches!(dv, Val::Other) {
                                    sub.unknown(res_reg);
                                } else {
                                    sub.set(res_reg, dv);
                                }
                                for cond in &callee.ensures {
                                    sub.ops(&cond.ops);
                                    if let Val::Bool(prop) = sub.get(cond.holds) {
                                        self.facts.push(prop);
                                    }
                                }
                                self.next = sub.next;
                            }
                        }
                    }
                }
            }
            Op::Ret(a) => {
                self.record_ensures(*a);
                return false;
            }
            Op::Break(_) => return false,
            other => {
                if let (Some(d), _) = crate::verify::parts(other) {
                    self.unknown(d);
                }
            }
        }
        true
    }
}

/// The places of `func` that can fault, in the order `oblige::of` lists
/// them after the obligations of the function as a whole: the body,
/// then the operations of each `requires`, then those of each `ensures`.
pub fn goals(func: &Func) -> Vec<Goal> {
    goals_in(func, &BTreeMap::new())
}

pub fn goals_in(func: &Func, types: &BTreeMap<String, TypeDef>) -> Vec<Goal> {
    let empty_fns = BTreeMap::new();
    goals_with(func, types, &empty_fns)
}

pub fn goals_in_module(func: &Func, module: &Module) -> Vec<Goal> {
    let fns: BTreeMap<String, &Func> = module.fns.iter().map(|f| (f.name.clone(), f)).collect();
    goals_with(func, &module.types, &fns)
}

fn walk_body<'a>(
    func: &'a Func,
    types: &'a BTreeMap<String, TypeDef>,
    fns: &'a BTreeMap<String, &'a Func>,
) -> Walk<'a> {
    let mut walk = Walk {
        func,
        types,
        fns,
        state: vec![Val::Other; func.regs.len()],
        facts: Vec::new(),
        next: 0,
        goals: Vec::new(),
        quiet: true,
        sizes: BTreeMap::new(),
        mul_atoms: Vec::new(),
        ensures_checks: vec![Some(Vec::new()); func.ensures.len()],
        req_checks: Vec::new(),
    };
    for p in &func.params {
        walk.unknown(*p);
    }
    for cond in &func.requires {
        walk.ops(&cond.ops);
        let holds = walk.truth(cond.holds);
        walk.facts.push(holds);
    }
    walk.quiet = false;
    walk.ops(&func.body);
    walk
}

fn goals_with(
    func: &Func,
    types: &BTreeMap<String, TypeDef>,
    fns: &BTreeMap<String, &Func>,
) -> Vec<Goal> {
    let mut walk = walk_body(func, types, fns);
    let enter = |walk: &mut Walk| {
        walk.state = vec![Val::Other; func.regs.len()];
        walk.facts.clear();
        walk.mul_atoms.clear();
        for p in &func.params {
            walk.unknown(*p);
        }
    };
    // Each `requires`, under those before it.
    enter(&mut walk);
    for cond in &func.requires {
        walk.ops(&cond.ops);
        let holds = walk.truth(cond.holds);
        walk.facts.push(holds);
    }
    // Each `ensures`, with nothing known: the body may have written any
    // register.
    for cond in &func.ensures {
        walk.state = vec![Val::Other; func.regs.len()];
        walk.facts.clear();
        for reg in 0..func.regs.len() {
            walk.unknown(reg as Reg);
        }
        walk.ops(&cond.ops);
    }
    walk.goals
}

/// The theorem IDs (`ob_{f}_n{number}`) emitted for `requires`/`ensures` contracts.
pub(crate) fn contract_theorem_ids(module: &Module, found: &[Obligation]) -> BTreeSet<String> {
    contract::contract_theorem_ids(module, found)
}

/// The name of the theorem of place `goal` of function `func`, both
/// counted from 0.
pub fn name(func: usize, goal: usize) -> String {
    format!("ob_{func}_{goal}")
}

/// The Lean file of `module`: a theorem for each place that is stated,
/// each followed by a line that has Lean print what its proof rests on.
/// `found` is `oblige::all` of the module.
pub fn file(module: &Module, found: &[Obligation]) -> String {
    let mut text = format!(
        "-- The obligations of a ruchy program, for Lean {LEAN_VERSION}.\n\
         -- Each theorem is one place where the program could fault. A place\n\
         -- whose theorem `omega` proves cannot.\n"
    );
    let cctx = contract::contract_ctx(module);
    let mut rest = found;
    for (f, func) in module.fns.iter().enumerate() {
        let goals = goals_in_module(func, module);
        let own = rest.iter().take_while(|o| o.func == func.name).count();
        let (mine, after) = rest.split_at(own);
        rest = after;
        contract::emit_fn_contract_theorems(
            f,
            func,
            &cctx.all[f],
            mine,
            &cctx.by_callee,
            &cctx.escaped,
            &mut text,
        );
        let first = mine.len().saturating_sub(goals.len());
        for (g, goal) in goals.iter().enumerate() {
            let what = match mine.get(first + g) {
                Some(o) => o.to_string(),
                None => format!("{}: a place `prove` does not list", func.name),
            };
            // The status is what `prove` says, not part of the statement.
            let what = what
                .rsplit_once(": ")
                .map_or(what.as_str(), |(head, _)| head);
            let _ = write!(text, "\n-- {what}\n");
            match &goal.lean {
                Some(lean) => {
                    let name = name(f, g);
                    let _ = write!(
                        text,
                        "theorem {name}{lean} := by\n  omega\n#print axioms {name}\n"
                    );
                }
                None => text.push_str("-- not stated\n"),
            }
        }
    }
    text
}

/// The theorems Lean proved, by name, from what it printed for `file`:
/// those it says rest on nothing or only on the axioms of its logic.
fn proved(printed: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut rest = printed;
    while let Some(at) = rest.find('\'') {
        rest = &rest[at + 1..];
        let Some((name, after)) = rest.split_once('\'') else {
            break;
        };
        let after = after.trim_start();
        let sound = if after.starts_with("does not depend on any axioms") {
            true
        } else if let Some(list) = after.strip_prefix("depends on axioms: [") {
            list.split_once(']').is_some_and(|(axioms, _)| {
                axioms
                    .split(',')
                    .all(|axiom| AXIOMS.contains(&axiom.trim()))
            })
        } else {
            false
        };
        if sound {
            names.insert(name.to_string());
        }
    }
    names
}

/// Marks as proven each obligation of `found` whose theorem Lean
/// proved, going by what Lean `printed` for the file of `module`. If a
/// place the walk found is not the kind `found` lists there, nothing is
/// marked and the function is named.
pub fn mark(module: &Module, found: &mut [Obligation], printed: &str) -> Result<(), String> {
    let proved = proved(printed);
    let mut marks = Vec::new();
    let mut at = 0;
    for (f, func) in module.fns.iter().enumerate() {
        let goals = goals_in_module(func, module);
        let own = found[at..]
            .iter()
            .take_while(|o| o.func == func.name)
            .count();
        let Some(first) = own.checked_sub(goals.len()) else {
            return Err(func.name.clone());
        };
        for (g, goal) in goals.iter().enumerate() {
            let slot = at + first + g;
            if found[slot].kind != goal.kind {
                return Err(func.name.clone());
            }
            if goal.lean.is_some() && proved.contains(&name(f, g)) {
                marks.push(slot);
            }
        }
        at += own;
    }
    for slot in marks {
        found[slot].status = Status::Proven;
    }
    contract::mark_contracts(module, found, &proved);
    Ok(())
}

#[cfg(test)]
#[path = "vc_tests.rs"]
mod tests;
