//! Termination of `total` functions.
//!
//! A function marked `total` is proven to end when all of these hold:
//!
//! 1. It has no `while` loop. A `for` loop runs over a range fixed
//!    before it starts.
//! 2. Every other declared function it calls or names is itself proven.
//!    Two functions that call each other are therefore never proven.
//! 3. It names itself only as the function of a call to itself, and
//!    one parameter gets smaller at every such call. Smaller means a
//!    name bound inside a constructor, tuple or `k + 1` pattern that
//!    matched the parameter, or matched a name that was already smaller.
//!    A name declared with `let mut` is never smaller.
//! 4. No function comes in from outside: no parameter has a function
//!    anywhere in its type.
//! 5. No function value, and no built-in, is handed a function to call
//!    back that itself takes a function. This shuts out a loop built by
//!    giving a function to itself through a declared type.
//!
//! The rules are a sufficient test, not a complete one: a function that
//! ends but is outside them is reported and runs as one not marked
//! `total`. Nothing is ever proven that these rules do not cover.
//!
//! A proven function can still fault, on a zero divisor or on the limit
//! on calls in progress. To end is not to succeed.

use crate::lex::Pos;
use crate::ordered::{Map, Set};
use crate::typed::{Fallback, TExpr, TFn, TKind, TPat, TStmt};
use crate::types::{Ty, TypeDef, TypeDefBody};
use std::collections::BTreeMap;

type Types = BTreeMap<String, TypeDef>;
type Why = (Pos, String);

/// Each `total` function that is not proven to end, in the order
/// declared, with a reason.
pub(crate) fn fallbacks(types: &Types, fns: &[TFn]) -> Vec<Fallback> {
    let marked: Vec<&TFn> = fns.iter().filter(|f| f.total).collect();
    let local: Vec<Result<Callees, Why>> = marked.iter().map(|f| alone(types, f)).collect();
    let proven = proven(&marked, &local);
    let mut out = Vec::new();
    for (f, facts) in marked.iter().zip(&local) {
        let found = match facts {
            Err(why) => Some(why.clone()),
            Ok(callees) => unproven_callee(callees, &proven, &marked),
        };
        // A function with nothing against it is one that was proven.
        if let Some((pos, why)) = found {
            out.push(Fallback {
                func: f.name.clone(),
                pos,
                msg: format!("`{}` is not proven to end: {why}", f.name),
            });
        }
    }
    out
}

/// The functions proven: the set grows from those that rely on no other
/// until nothing more can be added.
fn proven<'a>(marked: &[&'a TFn], local: &[Result<Callees, Why>]) -> Set<&'a str> {
    let mut proven = Set::new();
    loop {
        let before = proven.len();
        for (f, facts) in marked.iter().zip(local) {
            let sound = |callees: &Callees| callees.keys().all(|c| proven.contains(c.as_str()));
            if facts.as_ref().is_ok_and(sound) {
                proven.insert(f.name.as_str());
            }
        }
        if proven.len() == before {
            return proven;
        }
    }
}

/// A function relied on that is not proven, as a reason: of several,
/// the first by name.
fn unproven_callee(callees: &Callees, proven: &Set<&str>, marked: &[&TFn]) -> Option<Why> {
    let (name, pos) = callees.iter().find(|(c, _)| !proven.contains(c.as_str()))?;
    let kind = if marked.iter().any(|f| &f.name == name) {
        "not proven to end"
    } else {
        "not marked `total`"
    };
    Some((*pos, format!("it uses `{name}`, which is {kind}")))
}

/// The other declared functions a function uses, each with the first
/// place it is used.
type Callees = Map<String, Pos>;

/// What one function shows on its own: the functions it relies on, or
/// why it is outside the rules whatever they turn out to be.
fn alone(types: &Types, f: &TFn) -> Result<Callees, Why> {
    if f.effects.contains(crate::effect::Effects::EXEC) {
        let why = "it has the `exec` effect, and an external process is not known to end";
        return Err((f.pos, why.to_string()));
    }
    if f.params.iter().any(|(_, ty)| has_fn(ty, types)) {
        let why = "it takes a function, and a function from outside is not known to end";
        return Err((f.pos, why.to_string()));
    }
    let mut walk = Walk {
        types,
        me: &f.name,
        nparams: f.params.len(),
        scope: Vec::new(),
        calls: Vec::new(),
        callees: Callees::new(),
    };
    for (i, (name, _)) in f.params.iter().enumerate() {
        walk.scope.push((name, Some(Rel::Same(i))));
    }
    for e in f.requires.iter().chain(&f.ensures) {
        walk.expr(e)?;
    }
    walk.expr(&f.body)?;
    let Some((first, _)) = walk.calls.first() else {
        return Ok(walk.callees);
    };
    let shrinks = |i: usize| walk.calls.iter().all(|(_, smaller)| smaller[i]);
    if (0..f.params.len()).any(shrinks) {
        Ok(walk.callees)
    } else {
        let why = "no parameter gets smaller at every call to itself";
        Err((*first, why.to_string()))
    }
}

/// Whether a function is written anywhere in the type, the declared
/// types it names included.
fn has_fn(ty: &Ty, types: &Types) -> bool {
    fn go(ty: &Ty, types: &Types, seen: &mut Set<String>) -> bool {
        match ty {
            Ty::Fn(..) => true,
            Ty::Int
            | Ty::Nat
            | Ty::Fin(_)
            | Ty::F64
            | Ty::F32
            | Ty::Bool
            | Ty::Str
            | Ty::Param(_)
            | Ty::Var(_) => false,
            Ty::Vec(inner, _) | Ty::Secret(inner) => go(inner, types, seen),
            Ty::Tuple(items) => items.iter().any(|t| go(t, types, seen)),
            Ty::Named(name, args) => {
                if args.iter().any(|t| go(t, types, seen)) {
                    return true;
                }
                if !seen.insert(name.clone()) {
                    return false;
                }
                match types.get(name).map(|d| &d.body) {
                    Some(TypeDefBody::Record(fields)) => {
                        fields.iter().any(|(_, t)| go(t, types, seen))
                    }
                    Some(TypeDefBody::Variants(variants)) => variants
                        .iter()
                        .any(|(_, fields)| fields.iter().any(|t| go(t, types, seen))),
                    None => false,
                }
            }
        }
    }
    go(ty, types, &mut Set::new())
}

/// How a name stands to a parameter, by the parameter's index.
#[derive(Clone, Copy)]
enum Rel {
    /// It is the parameter.
    Same(usize),
    /// It is a strict part of the parameter.
    Below(usize),
}

fn below(rel: Rel) -> Rel {
    match rel {
        Rel::Same(i) | Rel::Below(i) => Rel::Below(i),
    }
}

struct Walk<'a> {
    types: &'a Types,
    me: &'a str,
    nparams: usize,
    /// The names in scope, innermost last.
    scope: Vec<(&'a str, Option<Rel>)>,
    /// Each call to itself: for each argument, whether it is smaller
    /// than the parameter it is given for.
    calls: Vec<(Pos, Vec<bool>)>,
    callees: Callees,
}

impl<'a> Walk<'a> {
    fn rel(&self, e: &TExpr) -> Option<Rel> {
        let TKind::Local(name) = &e.kind else {
            return None;
        };
        let found = self.scope.iter().rev().find(|(n, _)| n == name);
        found.and_then(|(_, rel)| *rel)
    }

    /// Binds the names of a pattern that matches the value of `e`.
    fn bind_from(&mut self, pat: &'a TPat, e: &TExpr) {
        match (pat, &e.kind) {
            (TPat::Tuple(pats), TKind::Tuple(items)) if pats.len() == items.len() => {
                for (p, item) in pats.iter().zip(items) {
                    self.bind_from(p, item);
                }
            }
            _ => {
                let rel = self.rel(e);
                self.bind(pat, rel);
            }
        }
    }

    fn bind(&mut self, pat: &'a TPat, rel: Option<Rel>) {
        match pat {
            TPat::Wild | TPat::Int(..) | TPat::Bool(_) | TPat::Str(_) => {}
            TPat::Var(name, _) => self.scope.push((name, rel)),
            TPat::Succ(name, _) => self.scope.push((name, rel.map(below))),
            TPat::Ctor { args: pats, .. } | TPat::Tuple(pats) => {
                for p in pats {
                    self.bind(p, rel.map(below));
                }
            }
        }
    }

    fn all(&mut self, items: &'a [TExpr]) -> Result<(), Why> {
        items.iter().try_for_each(|e| self.expr(e))
    }

    fn expr(&mut self, e: &'a TExpr) -> Result<(), Why> {
        match &e.kind {
            TKind::Int(_)
            | TKind::Float(_)
            | TKind::Str(_)
            | TKind::Bool(_)
            | TKind::Local(_)
            | TKind::Prim(_) => Ok(()),
            TKind::Global(name) => self.global(name, e.pos),
            TKind::App(head, args) => self.app(e.pos, head, args),
            TKind::Ctor { args: items, .. } | TKind::Tuple(items) | TKind::List(items) => {
                self.all(items)
            }
            TKind::Bin(_, a, b) | TKind::Index(a, b) => {
                self.expr(a)?;
                self.expr(b)
            }
            TKind::Un(_, a)
            | TKind::Field(a, _)
            | TKind::Len(a)
            | TKind::Proj(a, _)
            | TKind::Try(a) => self.expr(a),
            TKind::If(cond, then, other) => {
                self.expr(cond)?;
                self.expr(then)?;
                other.iter().try_for_each(|e| self.expr(e))
            }
            TKind::Match(scrutinee, arms) => {
                self.expr(scrutinee)?;
                for arm in arms {
                    let mark = self.scope.len();
                    self.bind_from(&arm.pat, scrutinee);
                    self.expr(&arm.body)?;
                    self.scope.truncate(mark);
                }
                Ok(())
            }
            TKind::Fun(params, body) => {
                let mark = self.scope.len();
                for (name, _) in params {
                    self.scope.push((name, None));
                }
                self.expr(body)?;
                self.scope.truncate(mark);
                Ok(())
            }
            TKind::Record(fields) => fields.iter().try_for_each(|(_, e)| self.expr(e)),
            TKind::Block(stmts) => {
                let mark = self.scope.len();
                stmts.iter().try_for_each(|s| self.stmt(s))?;
                self.scope.truncate(mark);
                Ok(())
            }
        }
    }

    /// A declared function named other than as the head of a call.
    fn global(&mut self, name: &str, pos: Pos) -> Result<(), Why> {
        if name != self.me {
            self.callees.or_insert(name.to_string(), pos);
            return Ok(());
        }
        let why = if self.nparams == 0 {
            "its value is defined by itself"
        } else {
            "it uses itself as a value"
        };
        Err((pos, why.to_string()))
    }

    fn app(&mut self, pos: Pos, head: &'a TExpr, args: &'a [TExpr]) -> Result<(), Why> {
        match &head.kind {
            TKind::Global(name) if name == self.me && args.len() == self.nparams => {
                let smaller = args
                    .iter()
                    .enumerate()
                    .map(|(i, a)| matches!(self.rel(a), Some(Rel::Below(at)) if at == i))
                    .collect();
                self.calls.push((pos, smaller));
            }
            TKind::Prim(_) => self.callbacks(args)?,
            _ => {
                self.callbacks(std::slice::from_ref(head))?;
                self.expr(head)?;
            }
        }
        self.all(args)
    }

    /// Refuses a function about to be called back that takes a function.
    fn callbacks(&self, given: &[TExpr]) -> Result<(), Why> {
        for g in given {
            if let Ty::Fn(params, _) = &g.ty {
                if params.iter().any(|t| has_fn(t, self.types)) {
                    let why = "it calls a function value that takes a function";
                    return Err((g.pos, why.to_string()));
                }
            }
        }
        Ok(())
    }

    fn stmt(&mut self, s: &'a TStmt) -> Result<(), Why> {
        match s {
            TStmt::Let {
                mutable,
                pat,
                value,
                ..
            } => {
                self.expr(value)?;
                if *mutable {
                    self.bind(pat, None);
                } else {
                    self.bind_from(pat, value);
                }
                Ok(())
            }
            TStmt::Open {
                size, name, value, ..
            } => {
                self.expr(value)?;
                self.scope.push((size, None));
                self.scope.push((name, None));
                Ok(())
            }
            TStmt::Assign { target, value, .. } => {
                self.expr(target)?;
                self.expr(value)
            }
            TStmt::For {
                var, lo, hi, body, ..
            } => {
                self.expr(lo)?;
                self.expr(hi)?;
                let mark = self.scope.len();
                self.scope.push((var, None));
                self.expr(body)?;
                self.scope.truncate(mark);
                Ok(())
            }
            TStmt::While { pos, .. } => Err((*pos, "it has a `while` loop".to_string())),
            TStmt::Expr(e) => self.expr(e),
        }
    }
}

pub fn fallback_names(typed: &crate::typed::Checked) -> Vec<String> {
    fallbacks(&typed.types, &typed.fns)
        .into_iter()
        .map(|f| f.func)
        .collect()
}
