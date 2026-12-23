//! Whether a program can recurse, so that it needs a big stack.

use super::inner;
use crate::ir::{Func, Module, Op};
use crate::types::TypeDefBody;
use std::collections::HashMap;

/// What a call of `f` runs: the operations of its contracts and its body.
pub(crate) fn runs(f: &Func) -> impl Iterator<Item = &[Op]> {
    let contracts = f.requires.iter().chain(&f.ensures);
    contracts.map(|c| &c.ops[..]).chain([&f.body[..]])
}

fn uses_variant(ops: &[Op]) -> bool {
    ops.iter()
        .any(|op| matches!(op, Op::Variant(..)) || inner(op).into_iter().any(uses_variant))
}

/// Whether the module makes values of a type it declares that can nest.
fn nests(module: &Module) -> bool {
    let known = ["Option", "Result", "IoError"];
    module.fns.iter().flat_map(runs).any(uses_variant)
        && (module.types.iter())
            .filter(|(name, _)| !known.contains(&name.as_str()))
            .any(|(_, def)| match &def.body {
                TypeDefBody::Variants(vs) => vs.iter().any(|(_, fields)| !fields.is_empty()),
                _ => false,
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
