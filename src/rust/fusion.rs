//! Pure-pipeline fusion and zero-`dyn Fn` call-site analysis for Rust emission.
//!
//! Provides read-only analysis during `emit` so direct `map(fn_ref, xs)`,
//! `fold(fn_ref, init, xs)`, `sum(map(fn_ref, xs))`, `fold(g, init, map(f, xs))`,
//! and `map(g, map(f, xs))` pipelines compile to tight loops with zero
//! `Rc<dyn Fn>` boxing and no intermediate `Vec` allocation while preserving
//! exact left-to-right IEEE-754 evaluation and fault order.

use crate::ir::{Func, Op, Reg};
use std::collections::{HashMap, HashSet};

/// Analysis of a function body for direct `FnRef` specialization and
/// pure-pipeline fusion (`sum(map(..))`, `fold(.., map(..))`, `map(.., map(..))`).
#[derive(Default)]
pub(crate) struct FusionPlan {
    /// Registers defined as a direct `Op::FnRef(reg, name)` (never overwritten).
    pub fn_refs: HashMap<Reg, String>,
    /// Registers defined as `Op::Prim(dst, "map", [f_reg, xs_reg])` whose ONLY
    /// consumer is `sum(dst)`, `fold(g, init, dst)`, or `map(g, dst)` where
    /// `f_reg` (and `g` when present) are known `FnRef`s. Maps
    /// `dst -> (fn_name, xs_reg)` so the producer `map` is skipped and the
    /// consumer emits a single fused loop.
    pub fused_maps: HashMap<Reg, (String, Reg)>,
    /// Registers that are consumed exclusively by a fused consumer and
    /// therefore should not allocate an intermediate `Vec`.
    pub skip_map_dsts: HashSet<Reg>,
    /// `FnRef` registers whose every use is specialized to a direct call
    /// (`map` or `fold`), so neither their `let mut rN` declaration nor their
    /// `Rc<dyn Fn>` closure wrapper needs to be emitted.
    pub dead_fn_refs: HashSet<Reg>,
}

/// Analyze a function body to find direct `FnRef` bindings and single-use
/// pure-pipeline `map` producers.
pub(crate) fn analyze(f: &Func) -> FusionPlan {
    let mut plan = FusionPlan::default();
    let mut def_count: HashMap<Reg, usize> = HashMap::new();
    let mut use_count: HashMap<Reg, usize> = HashMap::new();
    count_defs_uses(&f.body, &mut def_count, &mut use_count);

    // Collect single-definition FnRef registers (straight-line top-level).
    for op in &f.body {
        if let Op::FnRef(d, name) = op {
            if def_count.get(d).copied().unwrap_or(0) == 1 {
                plan.fn_refs.insert(*d, name.clone());
            }
        }
    }

    // Find straight-line `r_map = map(f, xs)` consumed ONLY by `sum(r_map)`,
    // `fold(g, init, r_map)`, or `map(g, r_map)` with no intervening fallible
    // op or mutation of `xs`.
    let mut pending_maps: HashMap<Reg, (String, Reg)> = HashMap::new();
    for op in &f.body {
        match op {
            Op::Prim(d, name, args) if name == "map" && args.len() == 2 => {
                // First check if this `map` is itself fusing an earlier pending `map`.
                if plan.fn_refs.contains_key(&args[0]) {
                    if let Some((fn_name, xs)) = pending_maps.remove(&args[1]) {
                        plan.skip_map_dsts.insert(args[1]);
                        plan.fused_maps.insert(args[1], (fn_name, xs));
                        pending_maps.clear();
                        continue;
                    }
                }
                pending_maps.clear();
                if def_count.get(d).copied().unwrap_or(0) == 1
                    && use_count.get(d).copied().unwrap_or(0) == 1
                {
                    if let Some(fn_name) = plan.fn_refs.get(&args[0]) {
                        pending_maps.insert(*d, (fn_name.clone(), args[1]));
                    }
                }
            }
            Op::Prim(_, name, args) if name == "sum" && args.len() == 1 => {
                if let Some((fn_name, xs)) = pending_maps.remove(&args[0]) {
                    plan.skip_map_dsts.insert(args[0]);
                    plan.fused_maps.insert(args[0], (fn_name, xs));
                }
                pending_maps.clear();
            }
            Op::Prim(_, name, args)
                if name == "fold" && args.len() == 3 && plan.fn_refs.contains_key(&args[0]) =>
            {
                if let Some((fn_name, xs)) = pending_maps.remove(&args[2]) {
                    plan.skip_map_dsts.insert(args[2]);
                    plan.fused_maps.insert(args[2], (fn_name, xs));
                }
                pending_maps.clear();
            }
            // Infallible register moves / constants / FnRef bindings may sit
            // between `map` and its consumer as long as they do not overwrite `xs`.
            Op::Const(w, _) | Op::Move(w, _) | Op::FnRef(w, _) => {
                pending_maps.retain(|_, (_, xs)| *xs != *w);
            }
            // Any other op could fault, have side effects, or mutate control flow:
            // never reorder a pending `map` past it.
            _ => {
                pending_maps.clear();
            }
        }
    }

    // Mark FnRef registers whose every use is a specialized `map`/`fold` callback
    // (and never referenced in contracts) so `Rc<dyn Fn>` boxing is elided completely.
    let mut contract_uses: HashMap<Reg, usize> = HashMap::new();
    let mut contract_defs: HashMap<Reg, usize> = HashMap::new();
    for c in f.requires.iter().chain(&f.ensures) {
        count_defs_uses(&c.ops, &mut contract_defs, &mut contract_uses);
        *contract_uses.entry(c.holds).or_insert(0) += 1;
    }
    let mut specialized_uses: HashMap<Reg, usize> = HashMap::new();
    count_specialized_fn_uses(&f.body, &plan.fn_refs, &mut specialized_uses);
    for &r in plan.fn_refs.keys() {
        let total = use_count.get(&r).copied().unwrap_or(0);
        let spec = specialized_uses.get(&r).copied().unwrap_or(0);
        let in_contract = contract_uses.get(&r).copied().unwrap_or(0) > 0;
        if total > 0 && total == spec && !in_contract {
            plan.dead_fn_refs.insert(r);
        }
    }

    plan
}

fn count_specialized_fn_uses(
    ops: &[Op],
    fn_refs: &HashMap<Reg, String>,
    out: &mut HashMap<Reg, usize>,
) {
    for op in ops {
        if let Op::Prim(_, name, args) = op {
            if ((name == "map" && args.len() == 2) || (name == "fold" && args.len() == 3))
                && fn_refs.contains_key(&args[0])
            {
                *out.entry(args[0]).or_insert(0) += 1;
            }
        }
        for sub in super::inner(op) {
            count_specialized_fn_uses(sub, fn_refs, out);
        }
    }
}

fn count_defs_uses(ops: &[Op], defs: &mut HashMap<Reg, usize>, uses: &mut HashMap<Reg, usize>) {
    for op in ops {
        let (dst, read) = crate::verify::parts(op);
        if let Some(d) = dst {
            *defs.entry(d).or_insert(0) += 1;
        }
        for r in read {
            *uses.entry(r).or_insert(0) += 1;
        }
        if let Op::For(v, _, _, _) = op {
            *defs.entry(*v).or_insert(0) += 1;
        }
        for sub in super::inner(op) {
            count_defs_uses(sub, defs, uses);
        }
    }
}

/// True if a function is a leaf function (makes no calls to any Ruchy function
/// or higher-order `map`/`fold`), so `rt.depth` and `rt.regs` need only be
/// range-checked without mutating `rt` on entry and exit.
pub(crate) fn is_leaf(f: &Func) -> bool {
    fn has_call(ops: &[Op]) -> bool {
        ops.iter().any(|op| match op {
            Op::Call(..) | Op::CallReg(..) => true,
            Op::Prim(_, name, _) if name == "map" || name == "fold" => true,
            _ => super::inner(op).into_iter().any(has_call),
        })
    }
    !has_call(&f.body)
}
