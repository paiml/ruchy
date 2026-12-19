//! Whether the arms of a `match` cover every value of the type matched,
//! and whether each arm can be reached.
//!
//! The arms are rows of patterns. A row of patterns is tested against the
//! rows above it one column at a time: the first column is split by the
//! ways a value of its type can be built, and each way is followed with
//! the rows that allow it.

use super::{Env, R};
use crate::lex::Pos;
use crate::typed::{TArm, TPat};
use crate::types::{Ty, TypeDefBody};
use crate::Error;
use std::collections::HashMap;

/// One way to build a value.
#[derive(Clone, Debug, PartialEq)]
enum Con {
    /// A variant of the named type, by its index.
    Variant(String, u32),
    Tuple,
    Bool(bool),
    /// The integers from the first to the last, both included.
    Range(u64, u64),
    Str(String),
    /// A string that no pattern in the column names.
    OtherStr,
}

#[derive(Clone, Debug, PartialEq)]
enum P {
    Any,
    Con(Con, Vec<P>),
}

fn lower(p: &TPat) -> P {
    let all = |args: &[TPat]| args.iter().map(lower).collect();
    match p {
        TPat::Wild | TPat::Var(..) => P::Any,
        TPat::Int(n, _) => P::Con(Con::Range(*n, *n), Vec::new()),
        TPat::Succ(_, k) => P::Con(Con::Range(*k, u64::MAX), Vec::new()),
        TPat::Bool(b) => P::Con(Con::Bool(*b), Vec::new()),
        TPat::Str(s) => P::Con(Con::Str(s.clone()), Vec::new()),
        TPat::Tuple(args) => P::Con(Con::Tuple, all(args)),
        TPat::Ctor { ty, index, args } => P::Con(Con::Variant(ty.clone(), *index), all(args)),
    }
}

/// Whether a pattern built with `pat` matches every value built with `con`.
fn allows(pat: &Con, con: &Con) -> bool {
    match (pat, con) {
        (Con::Range(a, b), Con::Range(lo, hi)) => a <= lo && hi <= b,
        _ => pat == con,
    }
}

/// The row as it applies to values built with `con`, which has `arity`
/// fields; none if its first pattern refuses them.
fn specialise(row: &[P], con: &Con, arity: usize) -> Option<Vec<P>> {
    let mut out = match &row[0] {
        P::Any => vec![P::Any; arity],
        P::Con(c, args) if allows(c, con) => args.clone(),
        P::Con(..) => return None,
    };
    out.extend_from_slice(&row[1..]);
    Some(out)
}

/// The integers from 0 to `top`, cut where a pattern in `heads` starts
/// or ends, so that each pattern allows all of a piece or none of it.
fn ranges(heads: &[&P], top: u64) -> Vec<Con> {
    let mut starts = vec![0];
    for head in heads {
        if let P::Con(Con::Range(lo, hi), _) = head {
            starts.push(*lo);
            starts.extend(hi.checked_add(1));
        }
    }
    starts.retain(|s| *s <= top);
    starts.sort_unstable();
    starts.dedup();
    let ends = starts.iter().skip(1).map(|s| s - 1).chain([top]);
    let pieces = starts.iter().zip(ends);
    pieces.map(|(lo, hi)| Con::Range(*lo, hi)).collect()
}

/// The ways to build a value of the type, each with the types of its
/// fields: every way, except for `Int`, where the values below zero are
/// left out (see below). Empty for a type that no pattern can take apart.
fn cons(env: &Env, ty: &Ty, heads: &[&P]) -> Vec<(Con, Vec<Ty>)> {
    let plain = |cs: Vec<Con>| cs.into_iter().map(|c| (c, Vec::new())).collect();
    match ty {
        Ty::Bool => plain(vec![Con::Bool(true), Con::Bool(false)]),
        Ty::Tuple(items) => vec![(Con::Tuple, items.clone())],
        Ty::Nat => plain(ranges(heads, u64::MAX)),
        // No pattern names an `Int` below zero, and those from zero up
        // are too many to name one by one: some piece here is always
        // left to an arm that takes anything, and so are the negatives.
        Ty::Int => plain(ranges(heads, i64::MAX as u64)),
        Ty::Str => {
            let mut all = Vec::new();
            for head in heads {
                if let P::Con(c @ Con::Str(_), _) = head {
                    if !all.contains(c) {
                        all.push(c.clone());
                    }
                }
            }
            all.push(Con::OtherStr);
            plain(all)
        }
        Ty::Named(name, args) => variants(env, name, args),
        _ => Vec::new(),
    }
}

fn variants(env: &Env, name: &str, args: &[Ty]) -> Vec<(Con, Vec<Ty>)> {
    let def = &env.types[name];
    let TypeDefBody::Variants(vs) = &def.body else {
        return Vec::new();
    };
    let by_name: HashMap<String, Ty> = def.params.iter().cloned().zip(args.to_vec()).collect();
    let mut out = Vec::new();
    for (i, (_, fields)) in vs.iter().enumerate() {
        let fields = fields.iter().map(|f| f.subst(&by_name, &HashMap::new()));
        out.push((Con::Variant(name.to_string(), i as u32), fields.collect()));
    }
    out
}

/// Values, one per column, that `row` matches and no row of `rows` does;
/// none if there are none. `tys` gives the type of each column.
fn left_over(env: &Env, rows: &[Vec<P>], row: &[P], tys: &[Ty]) -> Option<Vec<P>> {
    if tys.is_empty() {
        return rows.is_empty().then(Vec::new);
    }
    // A row that takes anything leaves nothing over, whatever the rest.
    if rows.iter().any(|r| r.iter().all(|p| *p == P::Any)) {
        return None;
    }
    let mut heads: Vec<&P> = rows.iter().map(|r| &r[0]).collect();
    heads.push(&row[0]);
    let taken_apart = heads.iter().any(|h| matches!(h, P::Con(..)));
    let ways = if taken_apart {
        cons(env, &tys[0], &heads)
    } else {
        Vec::new()
    };
    if ways.is_empty() {
        // No pattern looks inside this column.
        let rest: Vec<Vec<P>> = rows.iter().map(|r| r[1..].to_vec()).collect();
        let mut found = left_over(env, &rest, &row[1..], &tys[1..])?;
        found.insert(0, P::Any);
        return Some(found);
    }
    for (con, fields) in ways {
        let arity = fields.len();
        let Some(row) = specialise(row, &con, arity) else {
            continue;
        };
        let rows: Vec<Vec<P>> = rows
            .iter()
            .filter_map(|r| specialise(r, &con, arity))
            .collect();
        let tys: Vec<Ty> = fields.into_iter().chain(tys[1..].iter().cloned()).collect();
        if let Some(mut found) = left_over(env, &rows, &row, &tys) {
            let rest = found.split_off(arity);
            let mut out = vec![P::Con(con, found)];
            out.extend(rest);
            return Some(out);
        }
    }
    None
}

/// A value as it is shown in an error. `inner` is set for a field of a
/// constructor, which takes parentheses if it has fields of its own.
fn show(env: &Env, p: &P, inner: bool) -> String {
    let P::Con(con, args) = p else {
        return "_".to_string();
    };
    let list = |inner| -> Vec<String> { args.iter().map(|a| show(env, a, inner)).collect() };
    match con {
        Con::Tuple => format!("({})", list(false).join(", ")),
        Con::Bool(b) => b.to_string(),
        Con::Range(lo, _) => lo.to_string(),
        Con::Str(s) => format!("{s:?}"),
        Con::OtherStr => "_".to_string(),
        Con::Variant(ty, index) => {
            let TypeDefBody::Variants(vs) = &env.types[ty].body else {
                return "_".to_string();
            };
            let name = &vs[*index as usize].0;
            match (args.is_empty(), inner) {
                (true, _) => name.clone(),
                (false, false) => format!("{name} {}", list(true).join(" ")),
                (false, true) => format!("({name} {})", list(true).join(" ")),
            }
        }
    }
}

/// Refuses a `match` on a value of type `ty` that leaves a value
/// unmatched, or that has an arm no value can reach.
pub(crate) fn check(env: &Env, ty: &Ty, arms: &[TArm], pos: Pos) -> R<()> {
    let tys = [ty.clone()];
    let mut rows: Vec<Vec<P>> = Vec::new();
    for arm in arms {
        let row = vec![lower(&arm.pat)];
        if left_over(env, &rows, &row, &tys).is_none() {
            return Err(Error::at(
                arm.body.pos,
                "this arm is never reached: the arms above it match every value it could",
            ));
        }
        rows.push(row);
    }
    if let Some(found) = left_over(env, &rows, &[P::Any], &tys) {
        let shown = show(env, &found[0], false);
        return Err(Error::at(
            pos,
            format!("`match` does not cover every case: `{shown}` is not matched"),
        ));
    }
    Ok(())
}
