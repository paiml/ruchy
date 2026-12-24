//! Multi-stage pure-pipeline fusion and zero-`dyn Fn` call-site analysis for Rust emission.
//!
//! Fuses arbitrary straight-line chains of `map(f_k, ... map(f_1, xs))` into
//! `sum`, `fold`, or an outer `map` in a SINGLE loop with zero `Rc<dyn Fn>` boxing
//! and zero intermediate `Vec` allocations while preserving exact left-to-right
//! IEEE-754 evaluation.
//!
//! The interpreter runs the first function on every element before the
//! second sees one; the single loop runs both on each element. So only `pure`
//! functions share a loop, and when a later one faults, the earlier ones
//! first finish all elements (`maps`): their fault would have come first.

use crate::ir::{Func, Module, Op, Reg};
use crate::types::Ty;
use std::collections::{HashMap, HashSet};

/// Analysis of a function body for direct `FnRef` specialization and
/// multi-stage pure-pipeline fusion (`sum(map(..))`, `fold(.., map(..))`, `map(.., map(..))`).
#[derive(Default)]
pub(crate) struct FusionPlan {
    /// Registers defined as a direct `Op::FnRef(reg, name)` (never overwritten).
    pub fn_refs: HashMap<Reg, String>,
    /// Maps a consumed `map` destination register `r` to `(chain_of_fn_names, root_xs_reg)`.
    pub fused_maps: HashMap<Reg, (Vec<String>, Reg)>,
    /// Intermediate `map` destination registers skipped because their consumer
    /// fuses the entire chain.
    pub skip_map_dsts: HashSet<Reg>,
    /// `FnRef` registers whose every use is specialized to a direct call
    /// (`map` or `fold`), so neither their `let mut rN` declaration nor their
    /// `Rc<dyn Fn>` closure wrapper needs to be emitted.
    pub dead_fn_refs: HashSet<Reg>,
}

/// The functions that do nothing but compute, whatever they are given, and
/// that are sure to end: one that does not would keep the fault of an earlier
/// one from being told. So none has a `while`, none calls itself, and none
/// holds a function value: the effects of its caller leave out those of the
/// value, and what it calls is not known.
pub(crate) fn pure(module: &Module) -> HashSet<&str> {
    fn holds(ty: &Ty) -> bool {
        match ty {
            Ty::Fn(..) => true,
            Ty::Vec(of, _) | Ty::Secret(of) => holds(of),
            Ty::Tuple(all) | Ty::Named(_, all) => all.iter().any(holds),
            _ => false,
        }
    }
    /// Whether every call is one of `known`, and nothing loops without a bound.
    fn ends(ops: &[Op], known: &HashSet<&str>) -> bool {
        ops.iter().all(|op| match op {
            Op::Loop(_) => false,
            Op::Call(_, name, _) if !known.contains(name.as_str()) => false,
            _ => super::inner(op).into_iter().all(|ops| ends(ops, known)),
        })
    }
    let plain = |f: &&Func| f.effects.is_pure() && !f.regs.iter().any(holds);
    let mut left: Vec<&Func> = module.fns.iter().filter(plain).collect();
    let mut known = HashSet::new();
    // Those that call none, those that call only these, and so on: one that
    // calls itself, or is called by what it calls, never gets in.
    loop {
        let before = known.len();
        left.retain(|f| {
            let conds = f.requires.iter().chain(&f.ensures).map(|c| &c.ops);
            let all = conds.chain([&f.body]).all(|ops| ends(ops, &known));
            if all {
                known.insert(f.name.as_str());
            }
            !all
        });
        if known.len() == before {
            return known;
        }
    }
}

struct PendingMap {
    chain: Vec<String>,
    root_xs: Reg,
    /// Intermediate `map` dsts earlier in this chain (not yet committed to `skip_map_dsts`).
    inner_dsts: Vec<Reg>,
    /// The immediate input register to the latest `map` in this chain (when `chain.len() >= 2`).
    last_in: Option<Reg>,
}

/// Analyze a function body to find direct `FnRef` bindings and single-use
/// pure-pipeline `map` chains. `pure` names the functions that only compute.
pub(crate) fn analyze(f: &Func, pure: &HashSet<&str>) -> FusionPlan {
    let fits = |chain: &[String], next: &str| {
        pure.contains(next) && chain.iter().all(|one| pure.contains(one.as_str()))
    };
    let mut plan = FusionPlan::default();
    let mut def_count: HashMap<Reg, usize> = HashMap::new();
    let mut use_count: HashMap<Reg, usize> = HashMap::new();
    count_defs_uses(&f.body, &mut def_count, &mut use_count);

    for op in &f.body {
        if let Op::FnRef(d, name) = op {
            if def_count.get(d).copied().unwrap_or(0) == 1 {
                plan.fn_refs.insert(*d, name.clone());
            }
        }
    }

    let finalize_pending = |pending: &mut HashMap<Reg, PendingMap>, plan: &mut FusionPlan| {
        // If a pending chain had >= 2 stages (`map(g, map(f, xs))`) and was NOT
        // consumed by an outer `sum`/`fold`/`map`, fuse its inner stages into the
        // outermost `map` (which still executes and allocates 1 Vec).
        for (_, mut pm) in pending.drain() {
            if pm.chain.len() >= 2 {
                if let Some(prev_reg) = pm.last_in {
                    pm.chain.pop(); // outer map emits its own `g`
                    for skip in pm.inner_dsts {
                        plan.skip_map_dsts.insert(skip);
                    }
                    plan.fused_maps.insert(prev_reg, (pm.chain, pm.root_xs));
                }
            }
        }
    };

    let mut pending_maps: HashMap<Reg, PendingMap> = HashMap::new();
    for op in &f.body {
        match op {
            Op::Prim(d, name, args) if name == "map" && args.len() == 2 => {
                let single_use = def_count.get(d).copied().unwrap_or(0) == 1
                    && use_count.get(d).copied().unwrap_or(0) == 1;
                if let Some(fn_name) = plan.fn_refs.get(&args[0]).cloned() {
                    let fit = |pm: &PendingMap| fits(&pm.chain, &fn_name);
                    if pending_maps.get(&args[1]).is_some_and(fit) {
                        let Some(mut pm) = pending_maps.remove(&args[1]) else {
                            continue;
                        };
                        finalize_pending(&mut pending_maps, &mut plan);
                        pm.inner_dsts.push(args[1]);
                        if single_use {
                            pm.chain.push(fn_name);
                            pm.last_in = Some(args[1]);
                            pending_maps.insert(*d, pm);
                        } else {
                            for skip in pm.inner_dsts {
                                plan.skip_map_dsts.insert(skip);
                            }
                            plan.fused_maps.insert(args[1], (pm.chain, pm.root_xs));
                        }
                        continue;
                    }
                    finalize_pending(&mut pending_maps, &mut plan);
                    if single_use {
                        pending_maps.insert(
                            *d,
                            PendingMap {
                                chain: vec![fn_name],
                                root_xs: args[1],
                                inner_dsts: Vec::new(),
                                last_in: None,
                            },
                        );
                    }
                } else {
                    finalize_pending(&mut pending_maps, &mut plan);
                }
            }
            Op::Prim(_, name, args) if name == "sum" && args.len() == 1 => {
                if let Some(pm) = pending_maps.remove(&args[0]) {
                    for skip in pm.inner_dsts {
                        plan.skip_map_dsts.insert(skip);
                    }
                    plan.skip_map_dsts.insert(args[0]);
                    plan.fused_maps.insert(args[0], (pm.chain, pm.root_xs));
                }
                finalize_pending(&mut pending_maps, &mut plan);
            }
            Op::Prim(_, name, args)
                if name == "fold" && args.len() == 3 && plan.fn_refs.contains_key(&args[0]) =>
            {
                let fit = |pm: &PendingMap| {
                    plan.fn_refs
                        .get(&args[0])
                        .is_some_and(|g| fits(&pm.chain, g))
                };
                if !pending_maps.get(&args[2]).is_some_and(fit) {
                    // The `map` stays a loop of its own.
                } else if let Some(pm) = pending_maps.remove(&args[2]) {
                    for skip in pm.inner_dsts {
                        plan.skip_map_dsts.insert(skip);
                    }
                    plan.skip_map_dsts.insert(args[2]);
                    plan.fused_maps.insert(args[2], (pm.chain, pm.root_xs));
                }
                finalize_pending(&mut pending_maps, &mut plan);
            }
            Op::Const(w, _) | Op::Move(w, _) | Op::FnRef(w, _) => {
                // If `w` overwrites a pending root_xs, finalize that entry first.
                let clobbered: Vec<Reg> = pending_maps
                    .iter()
                    .filter(|(_, pm)| pm.root_xs == *w)
                    .map(|(k, _)| *k)
                    .collect();
                for k in clobbered {
                    if let Some(mut pm) = pending_maps.remove(&k) {
                        if pm.chain.len() >= 2 {
                            if let Some(prev_reg) = pm.last_in {
                                pm.chain.pop();
                                for skip in pm.inner_dsts {
                                    plan.skip_map_dsts.insert(skip);
                                }
                                plan.fused_maps.insert(prev_reg, (pm.chain, pm.root_xs));
                            }
                        }
                    }
                }
            }
            _ => {
                finalize_pending(&mut pending_maps, &mut plan);
            }
        }
    }
    finalize_pending(&mut pending_maps, &mut plan);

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
/// or higher-order `map`/`fold`, in its body or its contracts), so `rt.depth`
/// and `rt.regs` need only be range-checked without mutating `rt` on entry and
/// exit.
pub(crate) fn is_leaf(f: &Func) -> bool {
    fn has_call(ops: &[Op]) -> bool {
        ops.iter().any(|op| match op {
            Op::Call(..) | Op::CallReg(..) => true,
            Op::Prim(_, name, _) if name == "map" || name == "fold" => true,
            _ => super::inner(op).into_iter().any(has_call),
        })
    }
    !super::recursion::runs(f).any(has_call)
}
