//! Whether a program can recurse, so that it needs a big stack.

use super::inner;
use crate::ir::{Func, Module, Op, Reg};
use crate::types::{Ty, TypeDefBody};
use std::collections::{HashMap, HashSet};

/// What a call of `f` runs: the operations of its contracts and its body.
pub(crate) fn runs(f: &Func) -> impl Iterator<Item = &[Op]> {
    let contracts = f.requires.iter().chain(&f.ensures);
    contracts.map(|c| &c.ops[..]).chain([&f.body[..]])
}

fn makes(ops: &[Op]) -> bool {
    ops.iter().any(|op| {
        matches!(op, Op::Variant(..) | Op::Record(..)) || inner(op).into_iter().any(makes)
    })
}

/// Whether a function made in `ops`, of `f`, has captured one, or a value that
/// can hold one: each can hold the one before.
fn chains(module: &Module, f: &Func, ops: &[Op]) -> bool {
    let holds = |r: &Reg| f.regs[*r as usize].holds_fn(&module.types);
    ops.iter().any(|op| match op {
        Op::Closure(_, _, captured) => captured.iter().any(holds),
        _ => inner(op).into_iter().any(|ops| chains(module, f, ops)),
    })
}

/// Whether the type `t` leads to the declared type `name`: a value of `t` can
/// hold one, or a function in it takes or gives one. Such a function can be
/// given the value it is in, and so run again without a cycle in the calls.
fn leads<'a>(module: &'a Module, t: &'a Ty, name: &str, seen: &mut HashSet<&'a str>) -> bool {
    let mut any = |ts: &'a [Ty]| ts.iter().any(|t| leads(module, t, name, seen));
    match t {
        Ty::Vec(t, _) | Ty::Secret(t) => leads(module, t, name, seen),
        Ty::Tuple(ts) => any(ts),
        Ty::Fn(ts, t) => any(ts) || leads(module, t, name, seen),
        Ty::Named(own, args) => {
            own == name || any(args) || {
                let def = module.types.get(own).filter(|_| seen.insert(own));
                def.is_some_and(|def| match &def.body {
                    TypeDefBody::Record(fields) => {
                        (fields.iter()).any(|(_, t)| leads(module, t, name, seen))
                    }
                    TypeDefBody::Variants(variants) => (variants.iter().flat_map(|(_, ts)| ts))
                        .any(|t| leads(module, t, name, seen)),
                })
            }
        }
        _ => false,
    }
}

/// Whether the module makes values that can nest: functions that hold others,
/// or values of a type that leads to itself.
fn nests(module: &Module) -> bool {
    let own = |name: &String, t: &Ty| leads(module, t, name, &mut HashSet::new());
    let mut fns = module.fns.iter();
    if fns.any(|f| runs(f).any(|ops| chains(module, f, ops))) {
        return true;
    }
    module.fns.iter().flat_map(runs).any(makes)
        && (module.types.iter()).any(|(name, def)| match &def.body {
            TypeDefBody::Record(fields) => fields.iter().any(|(_, t)| own(name, t)),
            TypeDefBody::Variants(vs) => vs.iter().flat_map(|(_, ts)| ts).any(|t| own(name, t)),
        })
}

/// Adds the functions `ops` name to `out`. False if one is called that
/// is not named.
fn calls<'a>(ops: &'a [Op], out: &mut Vec<&'a str>) -> bool {
    ops.iter().all(|op| {
        if let Op::Call(_, name, _) | Op::FnRef(_, name) | Op::Closure(_, name, _) = op {
            out.push(name);
        }
        !matches!(op, Op::CallReg(..)) && inner(op).into_iter().all(|ops| calls(ops, out))
    })
}

/// Whether a function on the way (`false` in `seen`) is reached again.
fn cycle<'a>(
    name: &'a str,
    edges: &HashMap<&'a str, Vec<&'a str>>,
    seen: &mut HashMap<&'a str, bool>,
) -> bool {
    if let Some(done) = seen.get(name) {
        return !done;
    }
    seen.insert(name, false);
    let next = edges.get(name).map_or(&[][..], Vec::as_slice);
    let found = next.iter().any(|n| cycle(n, edges, seen));
    seen.insert(name, true);
    found
}

/// Whether any function in the module can recurse: directly, through
/// others, or through a function value.
pub(super) fn has_recursion(module: &Module) -> bool {
    if nests(module) {
        return true;
    }
    let mut edges = HashMap::new();
    for f in &module.fns {
        let mut out = Vec::new();
        if !runs(f).all(|ops| calls(ops, &mut out)) {
            return true;
        }
        edges.insert(f.name.as_str(), out);
    }
    let mut seen = HashMap::new();
    (module.fns.iter()).any(|f| cycle(&f.name, &edges, &mut seen))
}
